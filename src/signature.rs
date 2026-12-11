//! XML-DSig check of signed validation responses.
//!
//! NetLicensing signs the XML response of a licensee validation when the API key used has a
//! `privateKey`. The check accepts what NetLicensing produces and refuses everything else:
//!
//! - exactly one `ds:Signature`, a direct child of the document element;
//! - `SignedInfo` canonicalized with C14N 1.0, with or without comments;
//! - RSA signatures (SHA-1, which NetLicensing uses, or SHA-256/384/512) with a key of 2048 to
//!   8192 bits;
//! - exactly one `Reference`, with `URI=""`, the enveloped-signature transform and optionally a
//!   C14N 1.0 transform after it;
//! - the vendor's public key only: a key inside the document (`ds:KeyInfo`) is ignored.
//!
//! The parser refuses DTDs, so external entities cannot be loaded. After a successful check the
//! result is read from the canonical bytes covered by the digest, never from the input as received:
//! content outside the signed data (comments, a second signature) cannot reach the caller.

use std::fmt;

use aws_lc_rs::{constant_time, digest, signature as rsa};
use base64::Engine;
use roxmltree::{Document, Node, NodeId, NodeType, ParsingOptions};

use crate::error::{Error, Result};

const DSIG: &str = "http://www.w3.org/2000/09/xmldsig#";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const C14N: &str = "http://www.w3.org/TR/2001/REC-xml-c14n-20010315";
const C14N_WITH_COMMENTS: &str = "http://www.w3.org/TR/2001/REC-xml-c14n-20010315#WithComments";
const ENVELOPED: &str = "http://www.w3.org/2000/09/xmldsig#enveloped-signature";

/// Largest number of XML nodes read from a response; a validation response has a few hundred.
const MAX_NODES: u32 = 100_000;
/// Deepest element nesting that is canonicalized, which recurses once per level; a validation
/// response has fewer than ten.
const MAX_DEPTH: usize = 64;

/// The public key of an API key whose `privateKey` signs validation responses.
///
/// Build it from the PEM text (`-----BEGIN PUBLIC KEY-----`) that belongs to the private key you
/// stored on the API key token. Only RSA keys of 2048 to 8192 bits are accepted.
#[derive(Clone)]
pub struct PublicKey {
    der: Vec<u8>,
}

impl PublicKey {
    /// Read a PEM public key (`BEGIN PUBLIC KEY` or `BEGIN RSA PUBLIC KEY`), or its base64 body.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] when the text is a private key, is not base64, or is not an RSA
    /// public key of 2048 to 8192 bits.
    pub fn from_pem(pem: &str) -> Result<Self> {
        if pem.contains("PRIVATE KEY") {
            return Err(Error::Validation(
                "public_key holds a private key; pass the matching public key instead".into(),
            ));
        }
        let body: String = pem
            .lines()
            .filter(|line| !line.trim_start().starts_with("-----"))
            .flat_map(|line| line.chars())
            .filter(|char| !char.is_whitespace())
            .collect();
        let der = base64::engine::general_purpose::STANDARD
            .decode(body)
            .map_err(|_| Error::Validation("public_key is not a PEM public key".into()))?;
        rsa::ParsedPublicKey::new(&rsa::RSA_PKCS1_2048_8192_SHA256, &der).map_err(|_| {
            Error::Validation("public_key is not an RSA public key of 2048 to 8192 bits".into())
        })?;
        Ok(Self { der })
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PublicKey(RSA)")
    }
}

/// Check the signature of `xml` with `key` and return the signed content as canonical XML.
pub(crate) fn verify(xml: &str, key: &PublicKey) -> Result<String> {
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(xml, options)
        .map_err(|error| fail(format!("cannot read the document: {error}")))?;
    let root = document.root_element();

    let mut signatures = root
        .descendants()
        .filter(|node| is_dsig(*node, "Signature"));
    let signature = signatures
        .next()
        .ok_or_else(|| fail("the response is not signed".to_string()))?;
    if signatures.next().is_some() {
        return Err(fail("more than one ds:Signature".into()));
    }
    if signature.parent() != Some(root) {
        return Err(fail(
            "ds:Signature must be a direct child of the document element".into(),
        ));
    }

    let parts = elements(signature)?;
    let (signed_info, signature_value) =
        match parts.as_slice() {
            [signed_info, value, rest @ ..]
                if is_dsig(*signed_info, "SignedInfo")
                    && is_dsig(*value, "SignatureValue")
                    && rest.iter().all(|node| is_dsig(*node, "KeyInfo"))
                    && rest.len() <= 1 =>
            {
                (*signed_info, *value)
            }
            _ => return Err(fail(
                "ds:Signature must hold ds:SignedInfo, ds:SignatureValue and at most a ds:KeyInfo"
                    .into(),
            )),
        };

    // The signature covers SignedInfo as canonicalized with its own CanonicalizationMethod.
    let method = elements(signed_info)?
        .first()
        .filter(|node| is_dsig(**node, "CanonicalizationMethod"))
        .map(|node| algorithm(*node))
        .transpose()?
        .ok_or_else(|| fail("ds:SignedInfo must start with ds:CanonicalizationMethod".into()))?;
    let with_comments = match method {
        C14N => false,
        C14N_WITH_COMMENTS => true,
        other => return Err(fail(format!("unsupported canonicalization {other}"))),
    };
    for ancestor in signed_info.ancestors().filter(Node::is_element) {
        if ancestor
            .attributes()
            .any(|attribute| attribute.namespace() == Some(XML_NS))
        {
            return Err(fail(
                "xml:* attributes above ds:SignedInfo are not supported".into(),
            ));
        }
    }
    let signed_info_bytes = Canonicalizer::new(with_comments, None).subtree(signed_info)?;

    // Everything the check relies on is read back from the bytes the signature covers.
    let signed_info_document = Document::parse(&signed_info_bytes)
        .map_err(|error| fail(format!("cannot read ds:SignedInfo: {error}")))?;
    let info = SignedInfo::read(signed_info_document.root_element(), method)?;

    let signature_bytes = base64_text(signature_value)?;
    rsa::ParsedPublicKey::new(info.signature_algorithm, &key.der)
        .ok()
        .and_then(|parsed| {
            parsed
                .verify_sig(signed_info_bytes.as_bytes(), &signature_bytes)
                .ok()
        })
        .ok_or_else(|| {
            fail("the signature does not match the public key, or ds:SignedInfo was changed".into())
        })?;

    let signed_document = Canonicalizer::new(false, Some(signature.id())).document(&document)?;
    let actual = digest::digest(info.digest_algorithm, signed_document.as_bytes());
    constant_time::verify_slices_are_equal(actual.as_ref(), &info.digest_value)
        .map_err(|_| fail("digest mismatch: the signed content was changed".into()))?;
    Ok(signed_document)
}

struct SignedInfo {
    signature_algorithm: &'static rsa::RsaParameters,
    digest_algorithm: &'static digest::Algorithm,
    digest_value: Vec<u8>,
}

impl SignedInfo {
    fn read(signed_info: Node<'_, '_>, method: &str) -> Result<Self> {
        let [canonicalization, signature_method, reference] = elements(signed_info)?[..] else {
            return Err(fail(
                "ds:SignedInfo must hold CanonicalizationMethod, SignatureMethod and one Reference"
                    .into(),
            ));
        };
        if !is_dsig(canonicalization, "CanonicalizationMethod")
            || algorithm(canonicalization)? != method
        {
            return Err(fail(
                "ds:CanonicalizationMethod changed in canonical form".into(),
            ));
        }
        if !is_dsig(signature_method, "SignatureMethod") {
            return Err(fail("ds:SignatureMethod expected".into()));
        }
        let signature_algorithm = match algorithm(signature_method)? {
            "http://www.w3.org/2000/09/xmldsig#rsa-sha1" => {
                &rsa::RSA_PKCS1_2048_8192_SHA1_FOR_LEGACY_USE_ONLY
            }
            "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256" => &rsa::RSA_PKCS1_2048_8192_SHA256,
            "http://www.w3.org/2001/04/xmldsig-more#rsa-sha384" => &rsa::RSA_PKCS1_2048_8192_SHA384,
            "http://www.w3.org/2001/04/xmldsig-more#rsa-sha512" => &rsa::RSA_PKCS1_2048_8192_SHA512,
            other => return Err(fail(format!("unsupported signature method {other}"))),
        };

        if !is_dsig(reference, "Reference") {
            return Err(fail("ds:Reference expected".into()));
        }
        if reference.attribute("URI") != Some("") {
            return Err(fail(
                "only a reference to the whole document (URI=\"\") is supported".into(),
            ));
        }
        let (transforms, digest_method, digest_value) = match elements(reference)?[..] {
            [transforms, digest_method, digest_value] if is_dsig(transforms, "Transforms") => {
                (transforms, digest_method, digest_value)
            }
            _ => {
                return Err(fail(
                    "ds:Reference must hold Transforms, DigestMethod and DigestValue".into(),
                ))
            }
        };
        let algorithms = elements(transforms)?
            .into_iter()
            .map(|transform| {
                if is_dsig(transform, "Transform") {
                    algorithm(transform)
                } else {
                    Err(fail("ds:Transform expected".into()))
                }
            })
            .collect::<Result<Vec<_>>>()?;
        match algorithms.as_slice() {
            [ENVELOPED] | [ENVELOPED, C14N] | [ENVELOPED, C14N_WITH_COMMENTS] => {}
            _ => {
                return Err(fail(format!(
                    "unsupported transforms {algorithms:?}: only enveloped-signature and C14N"
                )))
            }
        }
        if !is_dsig(digest_method, "DigestMethod") || !is_dsig(digest_value, "DigestValue") {
            return Err(fail("ds:DigestMethod and ds:DigestValue expected".into()));
        }
        let digest_algorithm = match algorithm(digest_method)? {
            "http://www.w3.org/2000/09/xmldsig#sha1" => &digest::SHA1_FOR_LEGACY_USE_ONLY,
            "http://www.w3.org/2001/04/xmlenc#sha256" => &digest::SHA256,
            "http://www.w3.org/2001/04/xmldsig-more#sha384" => &digest::SHA384,
            "http://www.w3.org/2001/04/xmlenc#sha512" => &digest::SHA512,
            other => return Err(fail(format!("unsupported digest method {other}"))),
        };
        Ok(Self {
            signature_algorithm,
            digest_algorithm,
            digest_value: base64_text(digest_value)?,
        })
    }
}

fn fail(message: String) -> Error {
    Error::Signature(message)
}

fn is_dsig(node: Node<'_, '_>, name: &str) -> bool {
    node.is_element() && node.tag_name().namespace() == Some(DSIG) && node.tag_name().name() == name
}

/// Child elements of a signature element; anything but whitespace between them is refused.
fn elements<'a, 'input>(node: Node<'a, 'input>) -> Result<Vec<Node<'a, 'input>>> {
    let mut result = Vec::new();
    for child in node.children() {
        match child.node_type() {
            NodeType::Element => result.push(child),
            NodeType::Text if child.text().unwrap_or_default().trim().is_empty() => {}
            _ => {
                return Err(fail(format!(
                    "unexpected content in ds:{}",
                    node.tag_name().name()
                )))
            }
        }
    }
    Ok(result)
}

/// The `Algorithm` of an element that must have no parameters.
fn algorithm<'a>(node: Node<'a, '_>) -> Result<&'a str> {
    if !elements(node)?.is_empty() {
        return Err(fail(format!(
            "ds:{} parameters are not supported",
            node.tag_name().name()
        )));
    }
    node.attribute("Algorithm")
        .ok_or_else(|| fail(format!("ds:{} has no Algorithm", node.tag_name().name())))
}

fn base64_text(node: Node<'_, '_>) -> Result<Vec<u8>> {
    if node.children().any(|child| !child.is_text()) {
        return Err(fail(format!(
            "ds:{} must hold base64 text",
            node.tag_name().name()
        )));
    }
    let text: String = node
        .children()
        .filter_map(|child| child.text())
        .flat_map(str::chars)
        .filter(|char| !char.is_whitespace())
        .collect();
    let value = base64::engine::general_purpose::STANDARD
        .decode(text)
        .map_err(|_| fail(format!("ds:{} is not base64", node.tag_name().name())))?;
    if value.is_empty() {
        return Err(fail(format!("ds:{} is empty", node.tag_name().name())));
    }
    Ok(value)
}

/// Inclusive Canonical XML 1.0 (<https://www.w3.org/TR/2001/REC-xml-c14n-20010315>) of a whole
/// document or of one element and its descendants.
struct Canonicalizer {
    depth: usize,
    out: String,
    with_comments: bool,
    exclude: Option<NodeId>,
}

/// Namespace bindings: prefix (`None` for the default namespace) and URI.
type Bindings<'a> = Vec<(Option<&'a str>, &'a str)>;

impl Canonicalizer {
    fn new(with_comments: bool, exclude: Option<NodeId>) -> Self {
        Self {
            out: String::new(),
            depth: 0,
            with_comments,
            exclude,
        }
    }

    /// The whole document, without the excluded element.
    fn document(mut self, document: &Document<'_>) -> Result<String> {
        let mut after_root = false;
        for node in document.root().children() {
            match node.node_type() {
                NodeType::Element => {
                    self.element(node, &Vec::new())?;
                    after_root = true;
                }
                NodeType::Comment if !self.with_comments => {}
                NodeType::Comment | NodeType::PI => {
                    if after_root {
                        self.out.push('\n');
                    }
                    self.leaf(node);
                    if !after_root {
                        self.out.push('\n');
                    }
                }
                _ => {}
            }
        }
        Ok(self.out)
    }

    /// One element as a document subset: it renders every namespace in scope.
    fn subtree(mut self, node: Node<'_, '_>) -> Result<String> {
        self.element(node, &Vec::new())?;
        Ok(self.out)
    }

    fn element(&mut self, node: Node<'_, '_>, rendered: &Bindings<'_>) -> Result<()> {
        if self.depth == MAX_DEPTH {
            return Err(fail(format!(
                "elements nested deeper than {MAX_DEPTH} levels"
            )));
        }
        let in_scope: Bindings<'_> = node
            .namespaces()
            .filter(|namespace| namespace.name() != Some("xml"))
            .map(|namespace| (namespace.name(), namespace.uri()))
            .filter(|(prefix, uri)| prefix.is_some() || !uri.is_empty())
            .collect();
        for (index, (_, uri)) in in_scope.iter().enumerate() {
            if in_scope[..index].iter().any(|(_, other)| other == uri) {
                return Err(fail(format!(
                    "namespace {uri} is bound to more than one prefix"
                )));
            }
        }

        let name = qualified_name(
            &in_scope,
            node.tag_name().namespace(),
            node.tag_name().name(),
        )?;
        self.out.push('<');
        self.out.push_str(&name);

        let mut declarations: Vec<(Option<&str>, &str)> = in_scope
            .iter()
            .filter(|binding| !rendered.contains(binding))
            .copied()
            .collect();
        let has_default = in_scope.iter().any(|(prefix, _)| prefix.is_none());
        let rendered_default = rendered.iter().any(|(prefix, _)| prefix.is_none());
        if !has_default && rendered_default {
            declarations.push((None, ""));
        }
        declarations.sort_by_key(|(prefix, _)| prefix.unwrap_or(""));
        for (prefix, uri) in declarations {
            match prefix {
                Some(prefix) => {
                    self.out.push_str(" xmlns:");
                    self.out.push_str(prefix);
                }
                None => self.out.push_str(" xmlns"),
            }
            self.out.push_str("=\"");
            escape_attribute(&mut self.out, uri);
            self.out.push('"');
        }

        let mut attributes = node
            .attributes()
            .map(|attribute| {
                let name = match attribute.namespace() {
                    None => attribute.name().to_string(),
                    Some(XML_NS) => format!("xml:{}", attribute.name()),
                    Some(uri) => {
                        let prefix = in_scope
                            .iter()
                            .find(|(prefix, other)| prefix.is_some() && *other == uri)
                            .and_then(|(prefix, _)| *prefix)
                            .ok_or_else(|| fail(format!("no prefix for namespace {uri}")))?;
                        format!("{prefix}:{}", attribute.name())
                    }
                };
                Ok((
                    attribute.namespace().unwrap_or(""),
                    attribute.name(),
                    name,
                    attribute.value(),
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        attributes.sort_by(|left, right| (left.0, left.1).cmp(&(right.0, right.1)));
        for (_, _, name, value) in attributes {
            self.out.push(' ');
            self.out.push_str(&name);
            self.out.push_str("=\"");
            escape_attribute(&mut self.out, value);
            self.out.push('"');
        }
        self.out.push('>');

        for child in node.children() {
            match child.node_type() {
                NodeType::Element if Some(child.id()) == self.exclude => {}
                NodeType::Element => {
                    self.depth += 1;
                    self.element(child, &in_scope)?;
                    self.depth -= 1;
                }
                NodeType::Text => escape_text(&mut self.out, child.text().unwrap_or_default()),
                NodeType::Comment if !self.with_comments => {}
                NodeType::Comment | NodeType::PI => self.leaf(child),
                NodeType::Root => {}
            }
        }

        self.out.push_str("</");
        self.out.push_str(&name);
        self.out.push('>');
        Ok(())
    }

    fn leaf(&mut self, node: Node<'_, '_>) {
        if let Some(pi) = node.pi() {
            self.out.push_str("<?");
            self.out.push_str(pi.target);
            if let Some(value) = pi.value.filter(|value| !value.is_empty()) {
                self.out.push(' ');
                self.out.push_str(value);
            }
            self.out.push_str("?>");
        } else {
            self.out.push_str("<!--");
            self.out.push_str(node.text().unwrap_or_default());
            self.out.push_str("-->");
        }
    }
}

fn qualified_name(in_scope: &Bindings<'_>, namespace: Option<&str>, local: &str) -> Result<String> {
    let Some(uri) = namespace.filter(|uri| !uri.is_empty()) else {
        return Ok(local.to_string());
    };
    match in_scope.iter().find(|(_, other)| *other == uri) {
        Some((Some(prefix), _)) => Ok(format!("{prefix}:{local}")),
        Some((None, _)) => Ok(local.to_string()),
        None => Err(fail(format!("no prefix for namespace {uri}"))),
    }
}

fn escape_text(out: &mut String, text: &str) {
    for char in text.chars() {
        match char {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            other => out.push(other),
        }
    }
}

fn escape_attribute(out: &mut String, value: &str) {
    for char in value.chars() {
        match char {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#x9;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            other => out.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c14n(xml: &str, with_comments: bool) -> String {
        let document = Document::parse(xml).unwrap();
        Canonicalizer::new(with_comments, None)
            .document(&document)
            .unwrap()
    }

    #[test]
    fn c14n_follows_the_spec_examples() {
        // W3C C14N 1.0, section 3: empty elements, attribute order, namespace declarations.
        assert_eq!(
            c14n(
                r#"<?xml version="1.0"?><doc><e1   /><e2   ></e2><e3   name = "elem3"   id="elem3"   /><e5 a:attr="out" b:attr="sorted" attr2="all" attr="I'm" xmlns:b="http://www.ietf.org" xmlns:a="http://www.w3.org" xmlns="http://example.org"/></doc>"#,
                false
            ),
            r#"<doc><e1></e1><e2></e2><e3 id="elem3" name="elem3"></e3><e5 xmlns="http://example.org" xmlns:a="http://www.w3.org" xmlns:b="http://www.ietf.org" attr="I'm" attr2="all" b:attr="sorted" a:attr="out"></e5></doc>"#
        );
        // Section 3.4: character modifications.
        assert_eq!(
            c14n("<doc><text>First line&#x0d;&#10;Second line</text><value>&#x32;</value><compute><![CDATA[value>\"0\" && value<\"10\" ?\"valid\":\"error\"]]></compute><norm attr=' &apos;   &#x20;&#13;&#xa;&#9;   &apos; '/></doc>", false),
            "<doc><text>First line&#xD;\nSecond line</text><value>2</value><compute>value&gt;\"0\" &amp;&amp; value&lt;\"10\" ?\"valid\":\"error\"</compute><norm attr=\" '    &#xD;&#xA;&#x9;   ' \"></norm></doc>"
        );
    }

    #[test]
    fn c14n_handles_comments_and_processing_instructions() {
        let xml = "<?xml version=\"1.0\"?>\n<?xml-stylesheet href=\"doc.xsl\"?>\n<!-- before -->\n<doc>Hello<!-- inside --></doc>\n<!-- after -->";
        assert_eq!(
            c14n(xml, false),
            "<?xml-stylesheet href=\"doc.xsl\"?>\n<doc>Hello</doc>"
        );
        assert_eq!(
            c14n(xml, true),
            "<?xml-stylesheet href=\"doc.xsl\"?>\n<!-- before -->\n<doc>Hello<!-- inside --></doc>\n<!-- after -->"
        );
    }

    #[test]
    fn c14n_undeclares_the_default_namespace() {
        assert_eq!(
            c14n(r#"<a xmlns="urn:a"><b xmlns=""><c/></b></a>"#, false),
            r#"<a xmlns="urn:a"><b xmlns=""><c></c></b></a>"#
        );
    }

    #[test]
    fn subtree_renders_inherited_namespaces() {
        let document =
            Document::parse(r#"<r xmlns="urn:d" xmlns:p="urn:p"><s><t p:x="1"/></s></r>"#).unwrap();
        let s = document.root_element().first_child().unwrap();
        assert_eq!(
            Canonicalizer::new(false, None).subtree(s).unwrap(),
            r#"<s xmlns="urn:d" xmlns:p="urn:p"><t p:x="1"></t></s>"#
        );
    }

    #[test]
    fn ambiguous_prefixes_are_refused() {
        let document = Document::parse(r#"<a xmlns:x="urn:same" xmlns:y="urn:same"/>"#).unwrap();
        assert!(Canonicalizer::new(false, None).document(&document).is_err());
    }

    use aws_lc_rs::encoding::AsDer;
    use aws_lc_rs::rand::SystemRandom;
    use aws_lc_rs::signature::{KeyPair, RsaKeyPair, RSA_PKCS1_SHA256};

    const RSA_SHA256: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256";
    const SHA256: &str = "http://www.w3.org/2001/04/xmlenc#sha256";

    struct Signer {
        key_pair: RsaKeyPair,
        public_key: PublicKey,
    }

    impl Signer {
        fn new() -> Self {
            let key_pair = RsaKeyPair::generate(aws_lc_rs::rsa::KeySize::Rsa2048).unwrap();
            let der = key_pair.public_key().as_der().unwrap();
            let pem = base64::engine::general_purpose::STANDARD.encode(der.as_ref());
            Self {
                public_key: PublicKey::from_pem(&pem).unwrap(),
                key_pair,
            }
        }

        /// A document signed like NetLicensing does, with `signed_info_extra` appended to
        /// SignedInfo and `signature_extra` to Signature.
        fn sign(
            &self,
            c14n: &str,
            transforms: &str,
            signed_info_extra: &str,
            signature_extra: &str,
        ) -> String {
            let template = |digest: &str, value: &str| {
                format!(
                    r#"<ns2:netlicensing xmlns="{DSIG}" xmlns:ns2="urn:ctx" ttl="2030-01-01T00:00:00Z"><Signature><SignedInfo><CanonicalizationMethod Algorithm="{c14n}"/><SignatureMethod Algorithm="{RSA_SHA256}"/><Reference URI=""><Transforms>{transforms}</Transforms><DigestMethod Algorithm="{SHA256}"/><DigestValue>{digest}</DigestValue></Reference>{signed_info_extra}</SignedInfo><SignatureValue>{value}</SignatureValue>{signature_extra}</Signature><ns2:items><ns2:item type="ProductModuleValidation"><ns2:property name="valid">true</ns2:property></ns2:item></ns2:items></ns2:netlicensing>"#
                )
            };
            let engine = base64::engine::general_purpose::STANDARD;
            let draft = template("AA==", "AA==");
            let document = Document::parse(&draft).unwrap();
            let signature = document.root_element().first_child().unwrap();
            let canonical = Canonicalizer::new(false, Some(signature.id()))
                .document(&document)
                .unwrap();
            let digest = engine.encode(digest::digest(&digest::SHA256, canonical.as_bytes()));

            let with_digest = template(&digest, "AA==");
            let document = Document::parse(&with_digest).unwrap();
            let signed_info = document
                .root_element()
                .first_child()
                .unwrap()
                .first_child()
                .unwrap();
            let bytes = Canonicalizer::new(c14n == C14N_WITH_COMMENTS, None)
                .subtree(signed_info)
                .unwrap();
            let mut value = vec![0; self.key_pair.public_modulus_len()];
            self.key_pair
                .sign(
                    &RSA_PKCS1_SHA256,
                    &SystemRandom::new(),
                    bytes.as_bytes(),
                    &mut value,
                )
                .unwrap();
            template(&digest, &engine.encode(value))
        }
    }

    fn enveloped() -> String {
        format!(r#"<Transform Algorithm="{ENVELOPED}"/>"#)
    }

    fn error(xml: &str, key: &PublicKey) -> String {
        match verify(xml, key) {
            Err(Error::Signature(message)) => message,
            other => panic!("expected a signature error, got {other:?}"),
        }
    }

    #[test]
    fn sha256_signatures_with_both_canonicalizations_verify() {
        let signer = Signer::new();
        for c14n in [C14N, C14N_WITH_COMMENTS] {
            let transforms = format!(r#"{}<Transform Algorithm="{C14N}"/>"#, enveloped());
            let xml = signer.sign(
                c14n,
                &transforms,
                "",
                "<KeyInfo><KeyName>ignored</KeyName></KeyInfo>",
            );
            let signed = verify(&xml, &signer.public_key).unwrap();
            assert!(!signed.contains("Signature"));
            assert!(signed.contains(r#"<ns2:property name="valid">true</ns2:property>"#));
        }
    }

    #[test]
    fn structure_outside_the_profile_is_refused() {
        let signer = Signer::new();
        let key = &signer.public_key;
        let cases = [
            (
                signer.sign("urn:other-c14n", &enveloped(), "", ""),
                "unsupported canonicalization",
            ),
            (
                signer.sign(C14N, &enveloped(), "<Reference URI=\"\"/>", ""),
                "one Reference",
            ),
            (
                signer.sign(C14N, &enveloped(), "", "<Object/>"),
                "at most a ds:KeyInfo",
            ),
            (
                signer.sign(C14N, "<Transform/>", "", ""),
                "has no Algorithm",
            ),
            (
                signer.sign(C14N, "<Other/>", "", ""),
                "ds:Transform expected",
            ),
            (
                signer.sign(
                    C14N,
                    &format!(r#"<Transform Algorithm="{ENVELOPED}"><XPath/></Transform>"#),
                    "",
                    "",
                ),
                "parameters are not supported",
            ),
        ];
        for (xml, expected) in cases {
            let message = error(&xml, key);
            assert!(message.contains(expected), "{expected}: {message}");
        }

        let valid = signer.sign(C14N, &enveloped(), "", "");
        let replace = |from: &str, to: &str| valid.replacen(from, to, 1);
        let cases = [
            (replace(SHA256, "urn:md5"), "unsupported digest"),
            (replace("<DigestMethod", "<Other"), ""),
            (
                replace("<SignatureValue>", "<SignatureValue><x/>"),
                "base64",
            ),
            (
                replace("<SignatureValue>", "<SignatureValue>!"),
                "not base64",
            ),
            (
                replace("<Signature>", "<Signature>text"),
                "unexpected content",
            ),
            (
                replace("<SignedInfo>", "<SignedInfo><!--c-->"),
                "unexpected content",
            ),
            (
                replace(
                    r#"ttl="2030-01-01T00:00:00Z""#,
                    r#"ttl="2030-01-01T00:00:00Z" xml:lang="en""#,
                ),
                "xml:* attributes",
            ),
        ];
        for (xml, expected) in cases {
            let message = error(&xml, key);
            assert!(message.contains(expected), "{expected}: {message}");
        }
    }

    #[test]
    fn signature_with_empty_value_is_refused() {
        let signer = Signer::new();
        let xml = signer.sign(C14N, &enveloped(), "", "");
        let start = xml.find("<SignatureValue>").unwrap() + "<SignatureValue>".len();
        let end = xml.find("</SignatureValue>").unwrap();
        let empty = format!("{}{}", &xml[..start], &xml[end..]);
        assert!(error(&empty, &signer.public_key).contains("empty"));
    }

    #[test]
    fn public_key_debug_hides_the_key() {
        assert_eq!(format!("{:?}", Signer::new().public_key), "PublicKey(RSA)");
    }

    #[test]
    fn private_keys_and_garbage_are_refused_as_public_keys() {
        assert!(PublicKey::from_pem(
            "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----"
        )
        .is_err());
        assert!(PublicKey::from_pem("not a key").is_err());
        assert!(PublicKey::from_pem("AAAA").is_err());
    }
}
