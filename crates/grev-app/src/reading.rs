//! Reading documents in the background.
//!
//! A book's documents are read by a queue with a thread of its own. It takes each original, has
//! it read through [`ReadFiles`] (in the program, the reading helper), and keeps what was found
//! in the cache beside the book. The book itself is never written, so the screens go on
//! answering while documents are read, and whoever opened the book hears as each one is done.

use std::collections::{HashMap, HashSet, VecDeque};
use std::convert::Infallible;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use grev_docs::cache::{Cache, Known, Stored};
use grev_docs::helper::{ReadFiles, Request};
use grev_docs::reading::{PictureFormat, Reading, TextSource, codes};
use grev_store::{DocumentRow, Originals};

use crate::api::{CommandResult, Counted};
use crate::api::{
    DocumentIds, DocumentPageView, DocumentReadingView, DocumentThumbnailView, PageLineView,
    PageSource, ReadPageView, ReadingProgress, ReadingStatus,
};
use crate::app::{App, Done};
use crate::error::AppError;

/// Whether a file of this type has anything to read: PDFs, pictures and e-invoices. A bank's
/// statement file has already been read as a statement.
pub(crate) fn readable(media_type: &str) -> bool {
    media_type == "application/pdf"
        || media_type == "application/xml"
        || media_type.starts_with("image/")
}

/// What the queue holds and what it is reading, shared with the screens' questions.
#[derive(Default)]
pub(crate) struct Progress {
    waiting: VecDeque<(String, String)>,
    queued: HashSet<String>,
    current: Option<String>,
    /// Counts each change to what is queued or read, so that what was worked out from the
    /// readings is known to be out of date.
    generation: u64,
}

fn lock(progress: &Mutex<Progress>) -> MutexGuard<'_, Progress> {
    progress.lock().unwrap_or_else(PoisonError::into_inner)
}

enum Wake {
    Work,
    Stop,
}

/// The queue of originals to read, by hash, and the thread that reads them.
pub(crate) struct ReadingQueue {
    wake: Sender<Wake>,
    progress: Arc<Mutex<Progress>>,
    /// Nothing comes of this but its end, when the thread has ended and let go of the cache.
    at_work: Receiver<Infallible>,
}

impl ReadingQueue {
    pub(crate) fn start(
        reader: Box<dyn ReadFiles>,
        originals: Originals,
        cache: Cache,
        told: Box<dyn Fn(&str) + Send>,
    ) -> Self {
        let (wake, woken) = mpsc::channel();
        let (working, at_work) = mpsc::channel();
        let progress = Arc::new(Mutex::new(Progress::default()));
        let shared = Arc::clone(&progress);
        std::thread::Builder::new()
            .name("grev-reading".to_owned())
            .spawn(move || {
                work(reader, &originals, cache, &shared, &woken, &*told);
                drop(working);
            })
            .expect("a thread can always be started");
        Self {
            wake,
            progress,
            at_work,
        }
    }

    /// Whether the thread, which was told to end, has done so and let go of the cache by the time
    /// `limit` is over. It finishes the file it is reading first.
    pub(crate) fn has_ended_in(&self, limit: Duration) -> bool {
        self.at_work.recv_timeout(limit) == Err(RecvTimeoutError::Disconnected)
    }

    /// Adds originals to read, by hash and type, leaving out any already waiting.
    pub(crate) fn add(&self, documents: impl IntoIterator<Item = (String, String)>) {
        let mut progress = lock(&self.progress);
        let mut added = false;
        for (hash, media_type) in documents {
            if progress.queued.insert(hash.clone()) {
                progress.waiting.push_back((hash, media_type));
                added = true;
            }
        }
        if added {
            progress.generation += 1;
        }
        drop(progress);
        if added {
            let _ = self.wake.send(Wake::Work);
        }
    }

    fn status_of(&self, hash: &str) -> Option<ReadingStatus> {
        let progress = lock(&self.progress);
        if progress.current.as_deref() == Some(hash) {
            Some(ReadingStatus::Reading)
        } else if progress.queued.contains(hash) {
            Some(ReadingStatus::Waiting)
        } else {
            None
        }
    }

    fn waiting(&self) -> u32 {
        u32::try_from(lock(&self.progress).queued.len()).unwrap_or(u32::MAX)
    }

    /// A count that changes whenever a document is queued or read.
    fn generation(&self) -> u64 {
        lock(&self.progress).generation
    }
}

impl Drop for ReadingQueue {
    fn drop(&mut self) {
        // The thread finishes the file it is reading, then goes.
        let _ = self.wake.send(Wake::Stop);
    }
}

fn work(
    mut reader: Box<dyn ReadFiles>,
    originals: &Originals,
    mut cache: Cache,
    progress: &Mutex<Progress>,
    woken: &Receiver<Wake>,
    told: &dyn Fn(&str),
) {
    loop {
        let next = {
            let mut progress = lock(progress);
            let next = progress.waiting.pop_front();
            progress.current = next.as_ref().map(|(hash, _)| hash.clone());
            next
        };
        let Some((hash, media_type)) = next else {
            reader.rest();
            match woken.recv() {
                Ok(Wake::Work) => continue,
                Ok(Wake::Stop) | Err(_) => return,
            }
        };
        read_one(&mut *reader, originals, &mut cache, &hash, &media_type);
        {
            let mut progress = lock(progress);
            progress.queued.remove(&hash);
            progress.current = None;
            progress.generation += 1;
        }
        told(&hash);
        while let Ok(wake) = woken.try_recv() {
            if matches!(wake, Wake::Stop) {
                reader.rest();
                return;
            }
        }
    }
}

/// Reads one original and keeps what was found, or why nothing was. An original missing from
/// the documents folder is left alone: `grev verify` reports it.
pub(crate) fn read_one(
    reader: &mut dyn ReadFiles,
    originals: &Originals,
    cache: &mut Cache,
    hash: &str,
    media_type: &str,
) {
    let Ok(bytes) = originals.read(hash, media_type) else {
        return;
    };
    let started = Instant::now();
    let outcome = reader.read(
        &Request {
            media_type: media_type.to_owned(),
            languages: Vec::new(),
        },
        &bytes,
    );
    let took = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let now = jiff::Timestamp::now().to_string();
    // The cache can always be made again, so a failure to keep a reading only means it is read
    // again next time.
    let _ = match outcome {
        Ok((reading, pictures)) => {
            cache.save_read(hash, &reading, &pictures, &searchable(&reading), &now, took)
        }
        Err(refusal) => {
            cache.save_failed(hash, &refusal.code, refusal.detail.as_deref(), &now, took)
        }
    };
}

/// The words a reading is found by: its pages' text, and an e-invoice's own words.
pub(crate) fn searchable(reading: &Reading) -> String {
    let mut text = reading.text();
    if let Some(invoice) = &reading.invoice {
        let words = [
            invoice.seller.name.as_deref(),
            invoice.seller.vat_id.as_deref(),
            invoice.buyer.name.as_deref(),
            invoice.number.as_deref(),
            invoice.payment.reference.as_deref(),
        ];
        for word in words.into_iter().flatten() {
            text.push('\n');
            text.push_str(word);
        }
        for line in &invoice.lines {
            if let Some(name) = &line.name {
                text.push('\n');
                text.push_str(name);
            }
        }
    }
    text
}

/// A picture as an address a screen can show.
fn data_address(format: PictureFormat, bytes: &[u8]) -> String {
    format!(
        "data:{};base64,{}",
        format.media_type(),
        STANDARD.encode(bytes)
    )
}

/// A share of a page in ten-thousandths, as the screens take it.
pub(crate) fn ten_thousandths(share: f32) -> u32 {
    (share.clamp(0.0, 1.0) * 10_000.0).round() as u32
}

impl App {
    /// Starts reading the book's documents in the background with `reader`, telling `told` the
    /// hash of each original as it is read. Documents not read yet are queued at once.
    pub fn start_reading(
        &mut self,
        reader: Box<dyn ReadFiles>,
        told: Box<dyn Fn(&str) + Send>,
    ) -> Result<(), AppError> {
        // The book keeps a connection of its own open first: a cache held in memory lasts only
        // while some connection to it is open.
        self.with_cache(|_| Ok(()))?;
        let cache = Cache::open(&self.cache_place).map_err(AppError::cache)?;
        let queue = ReadingQueue::start(reader, self.store.originals().clone(), cache, told);
        self.reading = Some(queue);
        let documents = self.documents_newest_first()?;
        self.queue_unread(&documents);
        Ok(())
    }

    /// Stops reading in the background, once the document being read is done.
    pub(crate) fn stop_reading(&mut self) -> Option<ReadingQueue> {
        let queue = self.reading.take()?;
        let _ = queue.wake.send(Wake::Stop);
        Some(queue)
    }

    /// Reads documents now, before returning: for the command line, which has no time to wait
    /// in the background.
    pub fn read_now(&self, reader: &mut dyn ReadFiles, ids: &[String]) -> Result<(), AppError> {
        let mut rows = Vec::with_capacity(ids.len());
        for id in ids {
            rows.push(self.document_row(id)?);
        }
        let originals = self.store.originals();
        self.with_cache(|cache| {
            for row in rows.iter().filter(|row| readable(&row.media_type)) {
                read_one(reader, originals, cache, &row.hash, &row.media_type);
            }
            Ok(())
        })?;
        self.read_here.set(self.read_here.get() + 1);
        reader.rest();
        Ok(())
    }

    /// A count that changes whenever a document is queued, read or forgotten, here or in the
    /// background.
    pub(crate) fn reading_generation(&self) -> u64 {
        self.read_here.get() + self.reading.as_ref().map_or(0, ReadingQueue::generation)
    }

    /// Queues the readable documents among `rows` that have no reading yet, or only one that
    /// failed because the reading programs were missing.
    pub(crate) fn queue_unread(&self, rows: &[DocumentRow]) {
        let Some(queue) = &self.reading else {
            return;
        };
        let readable: Vec<&DocumentRow> = rows
            .iter()
            .filter(|row| readable(&row.media_type))
            .collect();
        if readable.is_empty() {
            return;
        }
        let hashes: Vec<&str> = readable.iter().map(|row| row.hash.as_str()).collect();
        let known = self
            .with_cache(|cache| cache.known(&hashes))
            .unwrap_or_default();
        queue.add(
            readable
                .into_iter()
                .filter(|row| match known.get(&row.hash) {
                    None => true,
                    Some(Known::Failed { code }) => code == codes::READER_MISSING,
                    Some(Known::Read { .. }) => false,
                })
                .map(|row| (row.hash.clone(), row.media_type.clone())),
        );
    }

    pub(crate) fn read_again(&mut self, request: &DocumentIds) -> Result<Done, AppError> {
        let mut rows = Vec::with_capacity(request.ids.len());
        for id in &request.ids {
            rows.push(self.document_row(id)?);
        }
        let readable: Vec<&DocumentRow> = rows
            .iter()
            .filter(|row| readable(&row.media_type))
            .collect();
        let _ =
            self.with_cache(|cache| readable.iter().try_for_each(|row| cache.forget(&row.hash)));
        self.read_here.set(self.read_here.get() + 1);
        if let Some(queue) = &self.reading {
            queue.add(
                readable
                    .iter()
                    .map(|row| (row.hash.clone(), row.media_type.clone())),
            );
        }
        let count = u32::try_from(readable.len()).unwrap_or(u32::MAX);
        Ok((
            CommandResult::ReadingAgain(Counted { count }),
            None,
            Vec::new(),
        ))
    }

    /// Whether documents are being read, and how many wait.
    pub(crate) fn reading_progress(&self) -> ReadingProgress {
        ReadingProgress {
            on: self.reading.is_some(),
            waiting: self.reading.as_ref().map_or(0, ReadingQueue::waiting),
        }
    }

    /// How far reading each of these documents has got.
    pub(crate) fn reading_statuses(&self, rows: &[&DocumentRow]) -> Vec<ReadingStatus> {
        let hashes: Vec<&str> = rows.iter().map(|row| row.hash.as_str()).collect();
        let known: HashMap<String, Known> = if hashes.is_empty() {
            HashMap::new()
        } else {
            self.with_cache(|cache| cache.known(&hashes))
                .unwrap_or_default()
        };
        rows.iter()
            .map(|row| self.status(row, known.get(&row.hash)))
            .collect()
    }

    fn status(&self, row: &DocumentRow, known: Option<&Known>) -> ReadingStatus {
        if !readable(&row.media_type) {
            return ReadingStatus::NothingToRead;
        }
        if let Some(status) = self
            .reading
            .as_ref()
            .and_then(|queue| queue.status_of(&row.hash))
        {
            return status;
        }
        match known {
            Some(Known::Read { .. }) => ReadingStatus::Read,
            Some(Known::Failed { code }) if code == codes::NOTHING_TO_READ => {
                ReadingStatus::NothingToRead
            }
            Some(Known::Failed { .. }) => ReadingStatus::Failed,
            None => ReadingStatus::NotRead,
        }
    }

    /// What reading found in one document.
    pub(crate) fn document_reading(&self, row: &DocumentRow) -> DocumentReadingView {
        let stored: Option<Stored> = if readable(&row.media_type) {
            self.with_cache(|cache| cache.stored(&row.hash))
                .ok()
                .flatten()
        } else {
            None
        };
        let known = stored
            .as_ref()
            .map(|stored| match (&stored.reading, &stored.code) {
                (Some(reading), _) => Known::Read {
                    pages: reading.page_count,
                },
                (None, code) => Known::Failed {
                    code: code.clone().unwrap_or_default(),
                },
            });
        let status = self.status(row, known.as_ref());
        let Some(stored) = stored else {
            return DocumentReadingView {
                status,
                code: None,
                page_count: 0,
                pages: Vec::new(),
                engine: None,
                text: String::new(),
                invoice: None,
                read_at: None,
                thumbnail: false,
            };
        };
        let reading = stored.reading;
        DocumentReadingView {
            status,
            code: stored.code,
            page_count: reading.as_ref().map_or(0, |reading| reading.page_count),
            pages: reading
                .as_ref()
                .map(|reading| {
                    reading
                        .pages
                        .iter()
                        .enumerate()
                        .map(|(index, page)| ReadPageView {
                            number: index as u32 + 1,
                            width: page.width.round() as u32,
                            height: page.height.round() as u32,
                            source: match page.source {
                                TextSource::Embedded => PageSource::Text,
                                TextSource::Recognised => PageSource::Recognised,
                                TextSource::None => PageSource::None,
                            },
                            picture: reading
                                .pictures
                                .iter()
                                .any(|picture| picture.page == Some(index as u32)),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            engine: reading.as_ref().and_then(|reading| reading.engine.clone()),
            text: reading.as_ref().map(Reading::text).unwrap_or_default(),
            thumbnail: reading.as_ref().is_some_and(|reading| {
                reading
                    .pictures
                    .iter()
                    .any(|picture| picture.page.is_none())
            }),
            invoice: reading.and_then(|reading| reading.invoice).map(Into::into),
            read_at: Some(stored.read_at),
        }
    }

    /// One page of a document as reading drew it, with its lines.
    pub fn document_page(&self, id: &str, number: u32) -> Result<DocumentPageView, AppError> {
        let row = self.document_row(id)?;
        let reading = self
            .with_cache(|cache| cache.stored(&row.hash))
            .ok()
            .flatten()
            .and_then(|stored| stored.reading);
        let index = number.checked_sub(1).ok_or(AppError::PageNotFound)?;
        // A document being read again has, for a moment, no pages to show; that is not a
        // fault, so the answer is a page with nothing on it yet.
        let Some(reading) = reading else {
            return Ok(DocumentPageView {
                number,
                picture: None,
                width: 0,
                height: 0,
                lines: Vec::new(),
            });
        };
        let page = reading
            .pages
            .get(index as usize)
            .ok_or(AppError::PageNotFound)?;
        let drawn = reading
            .pictures
            .iter()
            .find(|picture| picture.page == Some(index));
        let picture = match drawn {
            Some(drawn) => self
                .with_cache(|cache| {
                    Ok(cache
                        .picture(&row.hash, Some(index), drawn.format)
                        .ok()
                        .flatten())
                })
                .ok()
                .flatten()
                .map(|bytes| data_address(drawn.format, &bytes)),
            None => None,
        };
        Ok(DocumentPageView {
            number,
            width: drawn.map_or(0, |drawn| drawn.width),
            height: drawn.map_or(0, |drawn| drawn.height),
            picture,
            lines: page
                .lines
                .iter()
                .map(|line| PageLineView {
                    text: line.text.clone(),
                    x: ten_thousandths(line.area.x),
                    y: ten_thousandths(line.area.y),
                    width: ten_thousandths(line.area.width),
                    height: ten_thousandths(line.area.height),
                })
                .collect(),
        })
    }

    /// A document's thumbnail, once it has been read.
    pub fn document_thumbnail(&self, id: &str) -> Result<DocumentThumbnailView, AppError> {
        let row = self.document_row(id)?;
        if !readable(&row.media_type) {
            return Ok(DocumentThumbnailView { picture: None });
        }
        let picture = self
            .with_cache(|cache| {
                Ok(cache
                    .picture(&row.hash, None, PictureFormat::Jpeg)
                    .ok()
                    .flatten())
            })
            .ok()
            .flatten()
            .map(|bytes| data_address(PictureFormat::Jpeg, &bytes));
        Ok(DocumentThumbnailView { picture })
    }
}
