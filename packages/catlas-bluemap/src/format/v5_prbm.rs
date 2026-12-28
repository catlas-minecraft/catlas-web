use super::{DecodedHiresMesh, FormatError, TextureAtlas};
use crate::config::HiresSettings;

/// Header metadata parsed from a BlueMap v5 PRBM binary stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrbmHeader {
    pub version: u8,
    pub indexed: bool,
    pub attribute_count: u8,
}

/// Inspects the first byte of a BlueMap v5 PRBM file to identify format flags.
///
/// PRBM format specification:
/// - Byte 0 bits 0..4: format version (currently `1`)
/// - Byte 0 bit 7: indexed flag
pub fn inspect_prbm_header(bytes: &[u8]) -> Result<PrbmHeader, FormatError> {
    if bytes.len() < 4 {
        return Err(FormatError::InvalidData("PRBM buffer too short".into()));
    }
    let flags = bytes[0];
    let version = flags & 0x0f;
    let indexed = (flags & 0x80) != 0;
    let attribute_count = bytes[1];
    Ok(PrbmHeader {
        version,
        indexed,
        attribute_count,
    })
}

/// Extension point for BlueMap v5 PRBM binary hires tiles.
///
/// Currently returns [`FormatError::UnsupportedFormat`]; implementing the PRBM
/// attribute/material-group reader here automatically enables BlueMap v5 across
/// the entire renderer without changing tile scheduling or GPU code.
pub fn decode_hires_v5_prbm(
    bytes: &[u8],
    _tile_x: i32,
    _tile_z: i32,
    _settings: &HiresSettings,
    _atlas: &TextureAtlas,
) -> Result<DecodedHiresMesh, FormatError> {
    let header = inspect_prbm_header(bytes)?;
    Err(FormatError::UnsupportedFormat(format!(
        "BlueMap v5 PRBM (v{}, attrs={}) decoding is not implemented yet",
        header.version, header.attribute_count
    )))
}
