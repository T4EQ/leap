//! Payloads compatible with the QR importers in `leap-provision-site`.

use leap_api::types::LeapConfig;
use qrcode::{QrCode, render::svg};
use serde::Serialize;

/// An empty password denotes an open network. Preserve whitespace in credentials.
pub fn wifi_payload(ssid: &str, password: &str) -> Result<String, String> {
    if ssid.is_empty() || ssid.len() > 32 {
        return Err("SSID must contain between 1 and 32 bytes.".into());
    }
    fn escape(value: &str) -> String {
        let mut escaped = String::new();
        for ch in value.chars() {
            if matches!(ch, '\\' | ';' | ',' | ':' | '"') {
                escaped.push('\\');
            }
            escaped.push(ch);
        }
        escaped
    }
    let security = if password.is_empty() { "nopass" } else { "WPA" };
    Ok(format!(
        "WIFI:T:{security};S:{};P:{};;",
        escape(ssid),
        escape(password)
    ))
}

/// The provisioning importer expects version 1 with the configuration flattened.
pub fn leap_payload(config: &LeapConfig) -> Result<String, String> {
    let downloader = &config.downloader_config;
    let retry = &downloader.retry_params;
    if downloader.concurrent_downloads == 0 {
        return Err("Concurrent downloads must be a positive integer.".into());
    }
    if !retry.backoff_factor.is_finite() || retry.backoff_factor < 1.0 {
        return Err("Backoff factor must be a finite number at least 1.".into());
    }
    if config.s3_config.bucket.scheme() != "s3" || config.s3_config.bucket.host_str().is_none() {
        return Err("Bucket must be an S3 URI such as s3://my-bucket.".into());
    }

    #[derive(Serialize)]
    struct LeapConfigQr<'a> {
        version: u64,
        #[serde(flatten)]
        config: &'a LeapConfig,
    }

    serde_json::to_string(&LeapConfigQr { version: 1, config })
        .map_err(|_| "Could not encode the LEAP configuration.".into())
}

#[derive(Clone, PartialEq)]
pub struct QrImages {
    pub svg: String,
    pub png: Vec<u8>,
}

/// Render black-on-white images with the standard four-module quiet zone.
pub fn qr_images(payload: &str) -> Result<QrImages, String> {
    let code = QrCode::new(payload.as_bytes()).map_err(|_| {
        "These settings are too large for one QR code. Shorten the values and try again."
            .to_string()
    })?;
    let svg = code.render::<svg::Color>().min_dimensions(320, 320).build();
    let image = code
        .render::<image::Luma<u8>>()
        .min_dimensions(640, 640)
        .build();
    let mut png = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|_| "Could not create the PNG image.".to_string())?;
    Ok(QrImages {
        svg,
        png: png.into_inner(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use secrecy::ExposeSecret;
    use serde::Deserialize;
    use serde_json::json;

    #[test]
    fn wifi_escapes_reserved_characters_and_preserves_unicode_and_spaces() {
        assert_eq!(
            wifi_payload(" école;West\\ ", "a:b,c;d\\\" ").unwrap(),
            r#"WIFI:T:WPA;S: école\;West\\ ;P:a\:b\,c\;d\\\" ;;"#
        );
        assert_eq!(
            wifi_payload("school", "").unwrap(),
            "WIFI:T:nopass;S:school;P:;;"
        );
        assert!(wifi_payload("", "password").is_err());
        assert!(wifi_payload(&"é".repeat(17), "password").is_err());
        assert!(wifi_payload(&"é".repeat(16), "password").is_ok());
    }

    #[test]
    fn leap_exports_all_settings_in_the_provisioning_import_format() {
        let value = json!({
            "downloader_config": {
                "concurrent_downloads": 7,
                "update_interval": "45m",
                "retry_params": {"initial_backoff": "3s", "backoff_factor": 2.5, "max_backoff": "20m"}
            },
            "s3_config": {
                "bucket": "s3://school-videos/prefix",
                "access_key_id": "test-id",
                "secret_access_key": "test-secret",
                "endpoint_url": "https://storage.example.org",
                "force_path_style": true,
                "region": "eu-west-1"
            }
        });
        let config: LeapConfig = serde_json::from_value(value.clone()).unwrap();
        let payload = leap_payload(&config).unwrap();
        let mut expected = value;
        expected["version"] = json!(1);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&payload).unwrap(),
            expected
        );

        // Match the existing importer's versioned, flattened deserializer.
        #[derive(Deserialize)]
        struct Imported {
            version: u64,
            #[serde(flatten)]
            config: LeapConfig,
        }
        let imported: Imported = serde_json::from_str(&payload).unwrap();
        assert_eq!(imported.version, 1);
        assert_eq!(
            imported.config.s3_config.secret_access_key.expose_secret(),
            "test-secret"
        );
        assert!(qr_images(&payload).is_ok());

        let mut config = config;
        config.downloader_config.retry_params.backoff_factor = 1.0;
        let payload = leap_payload(&config).unwrap();
        let imported: Imported = serde_json::from_str(&payload).unwrap();
        assert_eq!(
            imported
                .config
                .downloader_config
                .retry_params
                .backoff_factor,
            1.0
        );

        for factor in [0.999, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            config.downloader_config.retry_params.backoff_factor = factor;
            assert!(leap_payload(&config).is_err());
        }
        config.downloader_config.retry_params.backoff_factor = 2.0;
        config.downloader_config.concurrent_downloads = 0;
        assert!(leap_payload(&config).is_err());
    }

    #[test]
    fn generated_qr_roundtrips_through_the_provisioning_decoder() {
        let payload = wifi_payload("School;West", "pass\\word:123").unwrap();
        let images = qr_images(&payload).unwrap();
        let image = image::load_from_memory(&images.png).unwrap().into_luma8();
        let mut decoder = quircs::Quirc::default();
        let decoded = decoder
            .identify(image.width() as usize, image.height() as usize, &image)
            .next()
            .unwrap()
            .unwrap()
            .decode()
            .unwrap();
        assert_eq!(decoded.payload, payload.as_bytes());
        assert!(images.svg.contains("<svg"));
        assert!(qr_images(&"x".repeat(10_000)).is_err());
    }
}
