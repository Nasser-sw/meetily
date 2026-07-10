// audio/transcription/cohere_provider.rs
//
// Cohere Transcribe Arabic provider backed by a local vLLM OpenAI-compatible
// speech-to-text endpoint. Meetily supplies VAD-filtered 16 kHz mono audio;
// vLLM runs the gated Hugging Face model outside the desktop process.

use super::provider::{TranscriptResult, TranscriptionError, TranscriptionProvider};
use async_trait::async_trait;
use reqwest::{
    multipart::{Form, Part},
    Url,
};
use serde::Deserialize;
use std::time::Duration;

pub const COHERE_PROVIDER_ID: &str = "cohere-arabic";
pub const DEFAULT_COHERE_MODEL: &str = "CohereLabs/cohere-transcribe-arabic-07-2026";
pub const DEFAULT_COHERE_ENDPOINT: &str = "http://127.0.0.1:8000/v1";

#[derive(Debug, Deserialize)]
struct TranscriptionResponse {
    text: String,
}

#[derive(Debug, Deserialize)]
struct ModelListResponse {
    data: Vec<ModelInfo>,
}

#[derive(Debug, Deserialize)]
struct ModelInfo {
    id: String,
}

#[derive(Debug, Clone)]
pub struct CohereProvider {
    client: reqwest::Client,
    endpoint: String,
    api_key: Option<String>,
    model: String,
}

impl CohereProvider {
    pub fn new(
        endpoint: impl Into<String>,
        api_key: Option<String>,
        model: impl Into<String>,
    ) -> Result<Self, TranscriptionError> {
        let endpoint = normalize_endpoint(&endpoint.into())?;
        let model = model.into().trim().to_string();
        if model.is_empty() {
            return Err(TranscriptionError::EngineFailed(
                "Cohere model name cannot be empty".to_string(),
            ));
        }

        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| TranscriptionError::EngineFailed(e.to_string()))?;

        Ok(Self {
            client,
            endpoint,
            api_key: api_key.filter(|key| !key.trim().is_empty()),
            model,
        })
    }

    pub async fn validate_model_available(&self) -> Result<(), TranscriptionError> {
        let mut request = self.client.get(format!("{}/models", self.endpoint));
        if let Some(api_key) = &self.api_key {
            request = request.bearer_auth(api_key);
        }

        let response = request.send().await.map_err(|error| {
            TranscriptionError::EngineFailed(format!(
                "Cannot reach Cohere transcription server at {}: {}",
                self.endpoint, error
            ))
        })?;
        let status = response.status();
        let body = response.text().await.unwrap_or_default();

        if !status.is_success() {
            return Err(TranscriptionError::EngineFailed(format!(
                "Cohere transcription server returned HTTP {}: {}",
                status,
                truncate_error_body(&body)
            )));
        }

        let models: ModelListResponse = serde_json::from_str(&body).map_err(|error| {
            TranscriptionError::EngineFailed(format!(
                "Cohere transcription server returned an invalid model list: {}",
                error
            ))
        })?;

        if models.data.iter().any(|model| model.id == self.model) {
            Ok(())
        } else {
            let available = models
                .data
                .iter()
                .map(|model| model.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            Err(TranscriptionError::EngineFailed(format!(
                "Model '{}' is not served by {}. Available models: {}",
                self.model,
                self.endpoint,
                if available.is_empty() {
                    "none"
                } else {
                    &available
                }
            )))
        }
    }

    fn resolve_language(language: Option<String>) -> Result<&'static str, TranscriptionError> {
        match language.as_deref().map(str::trim) {
            None | Some("") | Some("auto") | Some("ar") => Ok("ar"),
            Some("en") => Ok("en"),
            Some(other) => Err(TranscriptionError::UnsupportedLanguage(other.to_string())),
        }
    }
}

#[async_trait]
impl TranscriptionProvider for CohereProvider {
    async fn transcribe(
        &self,
        audio: Vec<f32>,
        language: Option<String>,
    ) -> Result<TranscriptResult, TranscriptionError> {
        const MINIMUM_SAMPLES: usize = 1600;
        if audio.len() < MINIMUM_SAMPLES {
            return Err(TranscriptionError::AudioTooShort {
                samples: audio.len(),
                minimum: MINIMUM_SAMPLES,
            });
        }

        let language = Self::resolve_language(language)?;
        let wav = encode_pcm16_wav(&audio, 16_000);
        let file = Part::bytes(wav)
            .file_name("meetily-chunk.wav")
            .mime_str("audio/wav")
            .map_err(|e| TranscriptionError::EngineFailed(e.to_string()))?;
        let form = Form::new()
            .part("file", file)
            .text("model", self.model.clone())
            .text("language", language.to_string())
            .text("response_format", "json");

        let mut request = self
            .client
            .post(format!("{}/audio/transcriptions", self.endpoint))
            .multipart(form);
        if let Some(api_key) = &self.api_key {
            request = request.bearer_auth(api_key);
        }

        let response = request.send().await.map_err(|error| {
            TranscriptionError::EngineFailed(format!(
                "Cohere transcription request failed: {}",
                error
            ))
        })?;
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(TranscriptionError::EngineFailed(format!(
                "Cohere transcription server returned HTTP {}: {}",
                status,
                truncate_error_body(&body)
            )));
        }

        let result: TranscriptionResponse = serde_json::from_str(&body).map_err(|error| {
            TranscriptionError::EngineFailed(format!(
                "Cohere transcription server returned invalid JSON: {}",
                error
            ))
        })?;

        Ok(TranscriptResult {
            text: result.text,
            confidence: None,
            is_partial: false,
        })
    }

    async fn is_model_loaded(&self) -> bool {
        self.validate_model_available().await.is_ok()
    }

    async fn get_current_model(&self) -> Option<String> {
        Some(self.model.clone())
    }

    fn provider_name(&self) -> &'static str {
        "Cohere Transcribe Arabic"
    }
}

fn normalize_endpoint(endpoint: &str) -> Result<String, TranscriptionError> {
    let endpoint = endpoint.trim().trim_end_matches('/');
    let parsed = reqwest::Url::parse(endpoint).map_err(|error| {
        TranscriptionError::EngineFailed(format!("Invalid Cohere endpoint: {}", error))
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(TranscriptionError::EngineFailed(
            "Cohere endpoint must use http:// or https://".to_string(),
        ));
    }

    if parsed.scheme() == "http" && !is_loopback_host(&parsed) {
        return Err(TranscriptionError::EngineFailed(
            "Remote Cohere endpoints must use HTTPS to protect meeting audio and the server API key"
                .to_string(),
        ));
    }

    if endpoint.ends_with("/v1") {
        Ok(endpoint.to_string())
    } else {
        Ok(format!("{}/v1", endpoint))
    }
}

fn is_loopback_host(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(address)) => address.is_loopback(),
        Some(url::Host::Ipv6(address)) => address.is_loopback(),
        _ => false,
    }
}

fn encode_pcm16_wav(audio: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_size = (audio.len() * std::mem::size_of::<i16>()) as u32;
    let mut wav = Vec::with_capacity(44 + data_size as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_size).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_size.to_le_bytes());

    for sample in audio {
        let sample = sample.clamp(-1.0, 1.0);
        let pcm = if sample < 0.0 {
            (sample * 32_768.0) as i16
        } else {
            (sample * 32_767.0) as i16
        };
        wav.extend_from_slice(&pcm.to_le_bytes());
    }
    wav
}

fn truncate_error_body(body: &str) -> String {
    const MAX_CHARS: usize = 500;
    let mut chars = body.chars();
    let truncated = chars.by_ref().take(MAX_CHARS).collect::<String>();
    if chars.next().is_some() {
        format!("{}...", truncated)
    } else {
        truncated
    }
}

#[tauri::command]
pub async fn cohere_test_connection(
    endpoint: String,
    api_key: Option<String>,
    model: Option<String>,
) -> Result<String, String> {
    let provider = CohereProvider::new(
        endpoint,
        api_key,
        model.unwrap_or_else(|| DEFAULT_COHERE_MODEL.to_string()),
    )
    .map_err(|error| error.to_string())?;
    provider
        .validate_model_available()
        .await
        .map_err(|error| error.to_string())?;
    Ok("Cohere transcription server is ready".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_vllm_endpoint() {
        assert_eq!(
            normalize_endpoint("http://127.0.0.1:8000").unwrap(),
            DEFAULT_COHERE_ENDPOINT
        );
        assert_eq!(
            normalize_endpoint("http://127.0.0.1:8000/v1/").unwrap(),
            DEFAULT_COHERE_ENDPOINT
        );
        assert_eq!(
            normalize_endpoint("http://localhost:8000").unwrap(),
            "http://localhost:8000/v1"
        );
    }

    #[test]
    fn requires_tls_for_remote_endpoints() {
        assert!(normalize_endpoint("http://10.0.0.20:8000").is_err());
        assert_eq!(
            normalize_endpoint("https://transcribe.example.com").unwrap(),
            "https://transcribe.example.com/v1"
        );
    }

    #[test]
    fn defaults_auto_language_to_arabic() {
        assert_eq!(CohereProvider::resolve_language(None).unwrap(), "ar");
        assert_eq!(
            CohereProvider::resolve_language(Some("auto".to_string())).unwrap(),
            "ar"
        );
        assert!(CohereProvider::resolve_language(Some("fr".to_string())).is_err());
    }

    #[test]
    fn writes_valid_pcm16_wav_header() {
        let wav = encode_pcm16_wav(&[-1.0, 0.0, 1.0], 16_000);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 6);
        assert_eq!(wav.len(), 50);
    }
}
