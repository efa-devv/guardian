use anyhow::Context;
use base64::Engine;
use hudsucker::certificate_authority::RcgenAuthority;
use hudsucker::rcgen::{
    date_time_ymd, BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose,
    PublicKeyData,
};
use hudsucker::rustls::crypto::aws_lc_rs;
use sha2::{Digest, Sha256};
use std::path::Path;

pub fn cargar_o_crear(dir: &Path) -> anyhow::Result<RcgenAuthority> {
    std::fs::create_dir_all(dir)?;
    let (ruta_cert, ruta_clave) = (dir.join("guardian-ca.pem"), dir.join("guardian-ca.key"));

    if !ruta_cert.exists() || !ruta_clave.exists() {
        let clave = KeyPair::generate()?;
        let mut p = CertificateParams::new(Vec::<String>::new())?;
        p.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        p.distinguished_name.push(DnType::CommonName, "Guardian Family AI - CA local");
        p.distinguished_name.push(DnType::OrganizationName, "Guardian Family AI (prototipo)");
        p.key_usages = vec![
            KeyUsagePurpose::KeyCertSign,
            KeyUsagePurpose::CrlSign,
            KeyUsagePurpose::DigitalSignature,
        ];
        p.not_before = date_time_ymd(2026, 1, 1);
        p.not_after = date_time_ymd(2030, 1, 1);
        std::fs::write(&ruta_cert, p.self_signed(&clave)?.pem())?;
        std::fs::write(&ruta_clave, clave.serialize_pem())?;
        println!("[agente] CA local creada en {}", dir.display());
    }

    let clave = KeyPair::from_pem(&std::fs::read_to_string(&ruta_clave)?).context("clave de la CA ilegible")?;
    // Chromium acepta esta huella con --ignore-certificate-errors-spki-list, asi la demo
    // no necesita instalar la CA en el almacen de confianza de Windows.
    let huella = base64::engine::general_purpose::STANDARD.encode(Sha256::digest(clave.subject_public_key_info()));
    std::fs::write(dir.join("spki.txt"), &huella)?;

    let emisor = Issuer::from_ca_cert_pem(&std::fs::read_to_string(&ruta_cert)?, clave).context("certificado de la CA ilegible")?;
    Ok(RcgenAuthority::new(emisor, 1_000, aws_lc_rs::default_provider()))
}
