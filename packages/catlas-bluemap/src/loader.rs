use crate::config::{BlueMapEndpoints, BlueMapSource, MapSettings, RootSettings};
use crate::format::{
    DecodedHiresMesh, DecodedLowresTile, TextureAtlas, decode_hires_tile,
    lowres_png::decode_lowres_png, v3_json::decode_textures_json,
};
use serde::de::DeserializeOwned;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{RequestCredentials, RequestInit, Response};

pub struct LoadedMapBundle {
    pub endpoints: BlueMapEndpoints,
    pub root: RootSettings,
    pub settings: MapSettings,
    pub atlas: TextureAtlas,
}

async fn fetch_bytes(url: &str) -> Result<Option<Vec<u8>>, String> {
    let window = web_sys::window().ok_or_else(|| "Missing browser window".to_owned())?;
    let init = RequestInit::new();
    init.set_credentials(RequestCredentials::Omit);
    let resp: Response = JsFuture::from(window.fetch_with_str_and_init(url, &init))
        .await
        .map_err(|_| format!("Network error loading {url}"))?
        .dyn_into()
        .map_err(|_| "Invalid fetch response".to_owned())?;
    if resp.status() == 404 {
        return Ok(None);
    }
    if !resp.ok() {
        return Err(format!("HTTP {} for {url}", resp.status()));
    }
    let buf = JsFuture::from(resp.array_buffer().map_err(|_| "Missing body".to_owned())?)
        .await
        .map_err(|_| "Failed reading response buffer".to_owned())?;
    Ok(Some(js_sys::Uint8Array::new(&buf).to_vec()))
}

async fn fetch_json<T: DeserializeOwned>(url: &str) -> Result<T, String> {
    let bytes = fetch_bytes(url)
        .await?
        .ok_or_else(|| format!("HTTP 404 for {url}"))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("Invalid JSON at {url}: {e}"))
}

pub async fn load_map_bundle(source: &BlueMapSource) -> Result<LoadedMapBundle, String> {
    let root_url =
        BlueMapEndpoints::root_settings_url(&source.base_url).map_err(|e| e.to_string())?;
    let root: RootSettings = fetch_json(&root_url).await?;
    let endpoints = BlueMapEndpoints::resolve(source, &root).map_err(|e| e.to_string())?;
    let settings: MapSettings = fetch_json(&endpoints.map_settings_url()).await?;
    let tex_bytes = fetch_bytes(&endpoints.textures_url())
        .await?
        .ok_or_else(|| format!("Missing textures.json at {}", endpoints.textures_url()))?;
    let atlas = decode_textures_json(&tex_bytes).map_err(|e| e.to_string())?;
    Ok(LoadedMapBundle {
        endpoints,
        root,
        settings,
        atlas,
    })
}

pub async fn load_hires_tile(
    endpoints: &BlueMapEndpoints,
    settings: &MapSettings,
    atlas: &TextureAtlas,
    x: i32,
    z: i32,
) -> Result<Option<DecodedHiresMesh>, String> {
    let url = endpoints.hires_tile_url(x, z);
    let Some(bytes) = fetch_bytes(&url).await? else {
        return Ok(None);
    };
    decode_hires_tile(endpoints.format(), &bytes, x, z, &settings.hires, atlas)
        .map(Some)
        .map_err(|e| e.to_string())
}

pub async fn load_lowres_tile(
    endpoints: &BlueMapEndpoints,
    settings: &MapSettings,
    lod: u8,
    x: i32,
    z: i32,
) -> Result<Option<DecodedLowresTile>, String> {
    let url = endpoints.lowres_tile_url(lod, x, z);
    let Some(bytes) = fetch_bytes(&url).await? else {
        return Ok(None);
    };
    decode_lowres_png(&bytes, lod, x, z, &settings.lowres)
        .map(Some)
        .map_err(|e| e.to_string())
}
