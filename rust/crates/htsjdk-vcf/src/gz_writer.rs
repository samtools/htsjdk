//! A `.vcf.gz` written record by record with its `.tbi` built as it goes:
//! `VariantContextWriterBuilder` of htsjdk 5.0.0 on a block-compressed output, which is a
//! `VCFWriter` over a `BlockCompressedOutputStream` with a `TabixIndexCreator(dict,
//! TabixFormat.VCF)` fed each record before its line is written.
//!
//! The position a record is indexed at is the stream's virtual pointer before its line, and the
//! final one is taken after `close` flushes the last block and before the terminator, so it is
//! the terminator's offset. The pointers are [`BgzfWriter::logical_file_pointer`]'s stand-ins,
//! resolved when the file is finished, so blocks are still deflated in parallel when the
//! [`BgzfWriter`] is: the bytes are the same either way. With a dictionary, a contig it does not
//! name is refused as 5.0.0's `getSequence(name).getSequenceLength()` refuses it. Suite
//! `vcf-gz-on-the-fly`.

use std::io::{self, Write};

use htsjdk_bgzf::BgzfWriter;
use htsjdk_tribble::tabix::{FeatureRef, TabixError, TabixFormat, TabixIndex, TabixIndexCreator};

use crate::encoder::{EncodeError, VcfEncoder};
use crate::header::VcfHeader;
use crate::indexed_writer::SequenceEntry;
use crate::variant::VariantContext;

/// Why a record or the file could not be written.
#[derive(Debug)]
pub enum GzWriteError {
    Io(io::Error),
    Encode(EncodeError),
    /// The index creator refused the record (out of order): `IllegalArgumentException`.
    Index(TabixError),
    /// The dictionary does not name the record's contig: 5.0.0's `NullPointerException`.
    NotInDictionary(String),
}

impl From<io::Error> for GzWriteError {
    fn from(error: io::Error) -> Self {
        GzWriteError::Io(error)
    }
}

struct Indexing<'a> {
    creator: TabixIndexCreator,
    dictionary: Option<&'a [SequenceEntry]>,
}

/// A `.vcf.gz` being written, its header already out.
pub struct VcfGzWriter<'a, W: Write> {
    bgzf: BgzfWriter<W>,
    encoder: VcfEncoder<'a>,
    indexing: Option<Indexing<'a>>,
    line: String,
}

impl<'a, W: Write> VcfGzWriter<'a, W> {
    /// Writes `header` (`VCFWriter.writeHeader`) and indexes nothing: the builder without
    /// `INDEX_ON_THE_FLY`, or writing to a stream.
    pub fn new(bgzf: BgzfWriter<W>, header: &'a VcfHeader) -> io::Result<Self> {
        Self::open(bgzf, header, None)
    }

    /// [`Self::new`] building the `.tbi` as records are added, with the builder's reference
    /// dictionary if it has one.
    pub fn indexed(
        bgzf: BgzfWriter<W>,
        header: &'a VcfHeader,
        dictionary: Option<&'a [SequenceEntry]>,
    ) -> io::Result<Self> {
        let indexing = Indexing {
            creator: TabixIndexCreator::new(TabixFormat::VCF),
            dictionary,
        };
        Self::open(bgzf, header, Some(indexing))
    }

    fn open(
        mut bgzf: BgzfWriter<W>,
        header: &'a VcfHeader,
        indexing: Option<Indexing<'a>>,
    ) -> io::Result<Self> {
        bgzf.write_all(header.write().as_bytes())?;
        Ok(Self {
            bgzf,
            encoder: VcfEncoder::new(header),
            indexing,
            line: String::new(),
        })
    }

    /// `VCFWriter.add`: indexed at the pointer before its line, then encoded and written.
    pub fn add(&mut self, vc: &VariantContext) -> Result<(), GzWriteError> {
        if let Some(indexing) = &mut self.indexing {
            let sequence_length = match indexing.dictionary {
                None => 0,
                Some(dictionary) => dictionary
                    .iter()
                    .find(|entry| entry.name == vc.contig)
                    .map(|entry| entry.length as i32)
                    .ok_or_else(|| GzWriteError::NotInDictionary(vc.contig.clone()))?,
            };
            let at = self.bgzf.logical_file_pointer()?;
            indexing
                .creator
                .add_feature(
                    FeatureRef {
                        contig: &vc.contig,
                        start: vc.start as i32,
                        end: vc.stop as i32,
                        // shortcut: htsjdk quotes the VariantContext's toString in its
                        // out-of-order refusal; the contig stands in until the port has one.
                        description: &vc.contig,
                        sequence_length,
                    },
                    at as i64,
                )
                .map_err(GzWriteError::Index)?;
        }
        self.line.clear();
        self.encoder
            .encode_into(vc, &mut self.line)
            .map_err(GzWriteError::Encode)?;
        self.line.push('\n');
        self.bgzf.write_all(self.line.as_bytes())?;
        Ok(())
    }

    /// `close`: the last block, the terminator, and the index finalized at the terminator's
    /// offset (`None` when not indexing).
    pub fn finish(mut self) -> Result<(W, Option<TabixIndex>), GzWriteError> {
        self.bgzf.flush()?;
        let end = match &self.indexing {
            Some(_) => self.bgzf.logical_file_pointer()?,
            None => 0,
        };
        self.bgzf.finish()?;
        let index = match self.indexing {
            None => None,
            Some(indexing) => {
                let mut index = indexing
                    .creator
                    .finish(end as i64)
                    .map_err(GzWriteError::Index)?;
                index.resolve_pointers(|pointer| self.bgzf.resolve_file_pointer(pointer));
                Some(index)
            }
        };
        Ok((self.bgzf.into_inner()?, index))
    }
}
