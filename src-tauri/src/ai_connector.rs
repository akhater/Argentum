use anyhow::{Result, anyhow};
use base64::{Engine as _, engine::general_purpose};
use image::{
    DynamicImage, GenericImageView, ImageFormat, RgbaImage, codecs::jpeg::JpegEncoder, imageops,
};
use reqwest::{Client, multipart};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::time::SystemTime;

/// How long the connector is waited for to answer the connection. There is no
/// total time: an inpainting can take as long as the model needs.
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// The most a reply is read: far above a full-resolution result, and what stops
/// a server that never ends.
const MAX_REPLY_BYTES: usize = 1 << 30;

/// The body of `response`, read up to `cap` bytes; an error past it.
async fn body_capped(mut response: reqwest::Response, cap: usize) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    if response.content_length().is_some_and(|n| n > cap as u64) {
        return Err(anyhow!("The AI connector's reply is too large"));
    }
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > cap {
            return Err(anyhow!("The AI connector's reply is too large"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

async fn text_capped(response: reqwest::Response) -> Result<String> {
    // An error message is short: more than this is cut, not an error.
    let mut body = body_capped(response, MAX_REPLY_BYTES).await?;
    body.truncate(64 * 1024);
    Ok(String::from_utf8_lossy(&body).into_owned())
}

async fn json_capped(response: reqwest::Response) -> Result<MiddlewareResponse> {
    Ok(serde_json::from_slice(
        &body_capped(response, MAX_REPLY_BYTES).await?,
    )?)
}

#[derive(Serialize)]
struct InpaintRequest {
    source_id: String,
    prompt: String,
    negative_prompt: String,
    mask_image_base64: String,
    seed: i64,
}

#[derive(Deserialize)]
struct MiddlewareResponse {
    x: u32,
    y: u32,
    color: String,
}

pub fn generate_source_id(path_str: &str) -> Result<String> {
    let path = Path::new(path_str);
    let metadata = fs::metadata(path)?;
    let mod_time = metadata
        .modified()
        .unwrap_or(SystemTime::UNIX_EPOCH)
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs();

    let mut hasher = blake3::Hasher::new();
    hasher.update(path_str.as_bytes());
    hasher.update(&mod_time.to_le_bytes());
    Ok(hasher.finalize().to_hex().to_string())
}

fn image_to_base64(img: &DynamicImage) -> Result<String> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png)?;
    Ok(general_purpose::STANDARD.encode(buf.get_ref()))
}

fn image_to_jpeg_bytes(img: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    let mut encoder = JpegEncoder::new_with_quality(&mut buf, quality);
    encoder.encode_image(&img.to_rgb8())?;
    Ok(buf.into_inner())
}

async fn upload_source_image(
    client: &Client,
    base_url: &str,
    source_id: &str,
    image: &DynamicImage,
    token: Option<&str>,
) -> Result<()> {
    let jpeg_bytes = image_to_jpeg_bytes(image, 95)?;

    let part = multipart::Part::bytes(jpeg_bytes)
        .file_name("source.jpg")
        .mime_str("image/jpeg")?;

    let form = multipart::Form::new()
        .text("source_id", source_id.to_string())
        .part("file", part);

    let mut req = client
        .post(format!("{}/upload_source", base_url))
        .multipart(form);

    if let Some(auth_token) = token {
        req = req.bearer_auth(auth_token);
    }

    let res = req.send().await?;

    if !res.status().is_success() {
        return Err(anyhow!("Upload failed: {}", text_capped(res).await?));
    }
    Ok(())
}

fn composite_full_res(
    response: MiddlewareResponse,
    full_width: u32,
    full_height: u32,
) -> Result<RgbaImage> {
    let crop_color_bytes = general_purpose::STANDARD.decode(&response.color)?;
    // The reply is a server's: its image is decoded within the usual limits.
    let mut reader =
        image::ImageReader::new(Cursor::new(&crop_color_bytes)).with_guessed_format()?;
    reader.limits(crate::mods::decode_limits::limits());
    let crop_color = reader.decode()?;

    let mut full_color = RgbaImage::new(full_width, full_height);
    imageops::overlay(
        &mut full_color,
        &crop_color,
        response.x.into(),
        response.y.into(),
    );

    Ok(full_color)
}

pub async fn check_status(address: &str) -> Result<bool> {
    let client = Client::new();
    let res = client
        .get(format!("http://{}/health", address))
        .send()
        .await;
    Ok(res.is_ok())
}

pub async fn process_inpainting(
    base_url: &str,
    source_path: &str,
    full_source_image: &DynamicImage,
    mask_image: &DynamicImage,
    prompt: String,
    token: Option<&str>,
) -> Result<RgbaImage> {
    let client = Client::builder().connect_timeout(CONNECT_TIMEOUT).build()?;
    let source_id = generate_source_id(source_path)?;
    let mask_b64 = image_to_base64(mask_image)?;
    let (w, h) = full_source_image.dimensions();

    let payload = InpaintRequest {
        source_id: source_id.clone(),
        prompt,
        negative_prompt: "blur, low quality, distortion, watermark".to_string(),
        mask_image_base64: mask_b64,
        seed: 0,
    };

    let url = format!("{}/inpaint", base_url);

    let mut req = client.post(&url).json(&payload);
    if let Some(auth_token) = token {
        req = req.bearer_auth(auth_token);
    }

    let response = req.send().await?;

    let middleware_data: MiddlewareResponse = if response.status() == 404 {
        upload_source_image(&client, base_url, &source_id, full_source_image, token).await?;

        let mut retry_req = client.post(&url).json(&payload);
        if let Some(auth_token) = token {
            retry_req = retry_req.bearer_auth(auth_token);
        }

        let retry_res = retry_req.send().await?;
        if !retry_res.status().is_success() {
            return Err(anyhow!(
                "AI generation failed after upload: {}",
                text_capped(retry_res).await?
            ));
        }
        json_capped(retry_res).await?
    } else if !response.status().is_success() {
        return Err(anyhow!(
            "AI generation failed: {}",
            text_capped(response).await?
        ));
    } else {
        json_capped(response).await?
    };

    composite_full_res(middleware_data, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// A server that answers one request with `bytes` of 'x' and the length it says.
    fn serve(bytes: usize, says: usize) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {says}\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(&vec![b'x'; bytes]);
        });
        format!("http://{address}")
    }

    #[tokio::test]
    async fn a_reply_within_the_cap_is_read_and_one_over_it_is_refused() {
        let ok = reqwest::get(serve(1000, 1000)).await.unwrap();
        assert_eq!(body_capped(ok, 1000).await.unwrap().len(), 1000);
        let over = reqwest::get(serve(1001, 1001)).await.unwrap();
        assert!(body_capped(over, 1000).await.is_err());
        // A server that says nothing of the length and keeps sending.
        let unsaid = reqwest::get(serve(5000, 5000)).await.unwrap();
        assert!(body_capped(unsaid, 1000).await.is_err());
    }
}
