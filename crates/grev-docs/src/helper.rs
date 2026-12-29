//! What passes between the program and its reading helper, over the helper's standard input
//! and output.
//!
//! Every message is a frame: its length as four bytes, least significant first, then that many
//! bytes. The helper first says that it is locked in and ready, before it is given anything. A
//! request is a frame of JSON followed by a frame holding the file to read. The helper answers
//! with frames of JSON: progress as it reads each page, then either the reading, followed by one
//! frame for each picture it made, or why the file could not be read.

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};

use crate::reading::Reading;

/// The largest frame either side accepts: a file of the largest size a book keeps, with room
/// to spare. A larger length can only mean a fault.
pub const LARGEST_FRAME: usize = 48 * 1024 * 1024;

/// What the helper is asked to read: the file in the frame that follows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub media_type: String,
    /// The languages to read text in, most likely first, as tags such as `de-DE`.
    #[serde(default)]
    pub languages: Vec<String>,
}

/// What the helper says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Answer {
    /// The helper runs inside its lock, and can be given files.
    Ready,
    /// A page has been read, so the clock for this file starts again.
    Progress { page: u32, pages: u32 },
    /// The file has been read. A frame for each of the reading's pictures follows, in order.
    Read { reading: Box<Reading> },
    /// The file could not be read: a code from [`crate::reading::codes`], and what went wrong
    /// in a library's own words.
    Refused {
        code: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
}

/// Why a file could not be read: a code from [`crate::reading::codes`], and what went wrong in a
/// library's own words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub code: String,
    pub detail: Option<String>,
}

impl Refusal {
    pub fn new(code: &str, detail: Option<String>) -> Self {
        Self {
            code: code.to_owned(),
            detail,
        }
    }
}

/// Something that reads files, a file at a time: the reading helper, or a stand-in for it in
/// tests. The engine reads through this, so that it never links the reading code itself.
pub trait ReadFiles: Send {
    /// Sees whether files can be read at all. If not, the code is
    /// [`NOT_LOCKED`](crate::reading::codes::NOT_LOCKED), and the detail says why.
    fn check(&mut self) -> Result<(), Refusal> {
        Ok(())
    }

    /// Reads one file, giving what reading found and the pictures it made, in the order the
    /// reading lists them. It too refuses with that code when files cannot be read at all.
    fn read(&mut self, request: &Request, bytes: &[u8])
    -> Result<(Reading, Vec<Vec<u8>>), Refusal>;

    /// There is nothing more to read for now, so a helper process may stop until there is.
    fn rest(&mut self) {}
}

/// Writes one frame and sends it on its way.
pub fn write_frame(out: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > LARGEST_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a frame larger than any file a book keeps",
        ));
    }
    out.write_all(&(bytes.len() as u32).to_le_bytes())?;
    out.write_all(bytes)?;
    out.flush()
}

/// Writes a message as a frame of JSON.
pub fn write_message(out: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let json = serde_json::to_vec(message).map_err(io::Error::other)?;
    write_frame(out, &json)
}

/// The next frame, or none when the stream ends cleanly between frames.
pub fn read_frame(input: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut length = [0; 4];
    let mut filled = 0;
    while filled < length.len() {
        match input.read(&mut length[filled..])? {
            0 if filled == 0 => return Ok(None),
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            read => filled += read,
        }
    }
    let length = u32::from_le_bytes(length) as usize;
    if length > LARGEST_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a frame larger than any file a book keeps",
        ));
    }
    let mut bytes = vec![0; length];
    input.read_exact(&mut bytes)?;
    Ok(Some(bytes))
}

/// The next message, read from a frame of JSON.
pub fn read_message<T: for<'de> Deserialize<'de>>(input: &mut impl Read) -> io::Result<Option<T>> {
    match read_frame(input)? {
        Some(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_and_files_travel_as_frames() {
        let mut wire = Vec::new();
        let request = Request {
            media_type: "application/pdf".to_owned(),
            languages: vec!["de-DE".to_owned()],
        };
        write_message(&mut wire, &request).unwrap();
        write_frame(&mut wire, b"%PDF-1.7").unwrap();

        let mut input = wire.as_slice();
        assert_eq!(read_message::<Request>(&mut input).unwrap(), Some(request));
        assert_eq!(
            read_frame(&mut input).unwrap().as_deref(),
            Some(&b"%PDF-1.7"[..])
        );
        assert_eq!(read_frame(&mut input).unwrap(), None);
    }

    #[test]
    fn a_stream_cut_part_way_through_a_frame_is_an_error() {
        let mut wire = Vec::new();
        write_frame(&mut wire, b"hello").unwrap();
        assert!(read_frame(&mut &wire[..3]).is_err());
        assert!(read_frame(&mut &wire[..6]).is_err());
        let huge = (LARGEST_FRAME as u32 + 1).to_le_bytes();
        assert!(read_frame(&mut &huge[..]).is_err());
    }
}
