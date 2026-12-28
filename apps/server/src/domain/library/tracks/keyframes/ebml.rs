//! EBML, the binary format a Matroska file is written in: elements one after the other, each with an
//! ID, how long its content is, then its content, which can hold elements itself.
//!
//! WatchClub decodes the few elements it needs, and ignores the others whatever they hold: files
//! often break the rules on elements that say nothing of their Keyframes.

use anyhow::Context;

use super::file::FileReader;

/// The longest header of an element: 4 bytes of ID, then 8 of length
const HEADER_MAX_LENGTH: u64 = 12;

/// The longest number an element holds, in bytes
const NUMBER_MAX_LENGTH: usize = 8;

/// What an element is, as the Matroska specification writes it, marker included, such as
/// `0x1654AE6B` for Tracks.
pub(super) type ElementId = u32;

/// An element of a file: what it is, and where it sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Element {
    pub id: ElementId,
    /// Where its header starts in the file
    pub position: u64,
    /// Where its content starts in the file
    pub content_position: u64,
    /// How long its content is, or None when it says it doesn't know, as one written while it was
    /// recorded does
    pub content_length: Option<u64>,
}

impl Element {
    /// Returns the element that starts at this place in the file, or None when none does: the place
    /// is past the end of the file, or holds something else. It only fails when the disk does.
    pub(super) fn at(file: &FileReader, position: u64) -> anyhow::Result<Option<Self>> {
        let Some(bytes_left) = file.size.checked_sub(position) else {
            return Ok(None);
        };
        let length = bytes_left.min(HEADER_MAX_LENGTH);
        let bytes = file.read_at(position, length)?;

        let element = Header::decode(&bytes).map(|(header, content)| {
            let header_length = bytes.len() - content.len();
            Self {
                id: header.id,
                position,
                content_position: position + header_length as u64,
                content_length: header.content_length,
            }
        });
        Ok(element)
    }

    /// Returns where the element ends in the file, or None when it says no length.
    pub(super) fn end(&self) -> Option<u64> {
        self.content_position.checked_add(self.content_length?)
    }

    /// Reads what the element holds, or returns None when it says no length, or one the file ends
    /// before.
    pub(super) fn read_content(&self, file: &FileReader) -> anyhow::Result<Option<Content>> {
        let Some(length) = self
            .content_length
            .filter(|_| self.end().is_some_and(|end| end <= file.size))
        else {
            return Ok(None);
        };
        file.read_at(self.content_position, length)
            .map(|bytes| Some(Content(bytes)))
    }
}

/// The content of an element that holds others, read from the file.
pub(super) struct Content(Vec<u8>);

impl Content {
    /// Returns the elements it holds. It fails when they don't fill it, as when a part of the file
    /// is damaged.
    pub(super) fn children(&self) -> anyhow::Result<Children<'_>> {
        Children::decode(&self.0)
    }
}

/// The elements that another one holds, in the order the file writes them.
pub(super) struct Children<'a>(Vec<(ElementId, &'a [u8])>);

impl<'a> Children<'a> {
    fn decode(mut bytes: &'a [u8]) -> anyhow::Result<Self> {
        let mut children = Vec::new();
        while !bytes.is_empty() {
            let (id, content, rest) =
                split_first_element(bytes).context("the file holds a damaged element")?;
            children.push((id, content));
            bytes = rest;
        }
        Ok(Self(children))
    }

    /// Returns what each element with this ID holds.
    pub(super) fn all(&self, id: ElementId) -> impl Iterator<Item = anyhow::Result<Children<'a>>> {
        self.contents(id).map(Children::decode)
    }

    /// Returns the number that the first element with this ID holds, or None without one, or when
    /// it's empty: it then stands for its default.
    pub(super) fn number(&self, id: ElementId) -> anyhow::Result<Option<u64>> {
        let Some(bytes) = self.contents(id).next().filter(|bytes| !bytes.is_empty()) else {
            return Ok(None);
        };
        anyhow::ensure!(
            bytes.len() <= NUMBER_MAX_LENGTH,
            "the file holds a number of {} bytes",
            bytes.len()
        );
        Ok(Some(big_endian(bytes)))
    }

    /// Returns the content of each element with this ID.
    fn contents(&self, id: ElementId) -> impl Iterator<Item = &'a [u8]> {
        self.0
            .iter()
            .filter(move |(child_id, _)| *child_id == id)
            .map(|(_, content)| *content)
    }
}

/// What an element starts with.
struct Header {
    id: ElementId,
    /// None when it doesn't know
    content_length: Option<u64>,
}

impl Header {
    /// Returns the header these bytes start with, and the bytes after it, or None when they start
    /// with none.
    fn decode(bytes: &[u8]) -> Option<(Self, &[u8])> {
        let (id, bytes) = split_variable_length(bytes, size_of::<ElementId>())?;
        let (length, bytes) = split_variable_length(bytes, size_of::<u64>())?;

        // A length's first bit set to 1 marks how many bytes it's written on, and isn't part of it.
        // Every other bit set to 1 says that the length isn't known
        let marker = 1 << (7 * length.len());
        let length = big_endian(length) - marker;
        let header = Self {
            id: u32::try_from(big_endian(id)).ok()?,
            content_length: (length != marker - 1).then_some(length),
        };
        Some((header, bytes))
    }
}

/// Returns the ID and the content of the element these bytes start with, and the bytes after it, or
/// None when they don't hold it whole.
fn split_first_element(bytes: &[u8]) -> Option<(ElementId, &[u8], &[u8])> {
    let (header, bytes) = Header::decode(bytes)?;
    let length = usize::try_from(header.content_length?).ok()?;
    let (content, rest) = bytes.split_at_checked(length)?;
    Some((header.id, content, rest))
}

/// Splits off the number these bytes start with, which says on how many bytes it's written: one more
/// than the zeros it starts with. None when it takes more than `max_length`, or than there are.
fn split_variable_length(bytes: &[u8], max_length: usize) -> Option<(&[u8], &[u8])> {
    let length = bytes.first()?.leading_zeros() as usize + 1;
    if length > max_length {
        return None;
    }
    bytes.split_at_checked(length)
}

/// Returns the number written on these bytes, 8 at most.
fn big_endian(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0, |number, byte| number << 8 | u64::from(*byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the ID and the content's length of the header these bytes start with.
    fn header(bytes: &[u8]) -> Option<(ElementId, Option<u64>)> {
        Header::decode(bytes).map(|(header, _)| (header.id, header.content_length))
    }

    #[test]
    fn decodes_a_header_on_any_number_of_bytes() {
        assert_eq!(header(&[0xEC, 0x85]), Some((0xEC, Some(5))));
        assert_eq!(header(&[0x4D, 0xBB, 0x40, 0x05]), Some((0x4DBB, Some(5))));
        assert_eq!(
            header(&[0x16, 0x54, 0xAE, 0x6B, 0x01, 0, 0, 0, 0, 0, 1, 0]),
            Some((0x1654_AE6B, Some(256)))
        );
    }

    #[test]
    fn decodes_an_unknown_length_on_any_number_of_bytes() {
        assert_eq!(header(&[0xEC, 0xFF]), Some((0xEC, None)));
        assert_eq!(header(&[0xEC, 0x7F, 0xFF]), Some((0xEC, None)));
        assert_eq!(
            header(&[0xEC, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]),
            Some((0xEC, None))
        );
    }

    #[test]
    fn decodes_no_header_of_other_bytes() {
        assert_eq!(header(&[]), None);
        // Zeros, as a damaged file holds
        assert_eq!(header(&[0; 12]), None);
        // An ID of 5 bytes
        assert_eq!(header(&[0x08, 0, 0, 0, 0, 0x81]), None);
        // A header cut short
        assert_eq!(header(&[0x16, 0x54]), None);
        assert_eq!(header(&[0xEC, 0x40]), None);
    }

    #[test]
    fn reads_the_first_of_repeated_numbers_and_none_of_an_empty_one() {
        let bytes = [0xD7, 0x82, 1, 2, 0xD7, 0x81, 9, 0x83, 0x80];

        let children = Children::decode(&bytes).unwrap();

        assert_eq!(children.number(0xD7).unwrap(), Some(258));
        assert_eq!(children.number(0x83).unwrap(), None);
        assert_eq!(children.number(0xB3).unwrap(), None);
    }

    #[test]
    fn fails_for_elements_that_dont_fill_their_parent() {
        // An element longer than what holds it, then one followed by zeros
        assert!(Children::decode(&[0xD7, 0x85, 1]).is_err());
        assert!(Children::decode(&[0xD7, 0x81, 1, 0, 0]).is_err());
    }
}
