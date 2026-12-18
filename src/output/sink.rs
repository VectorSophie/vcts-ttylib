use std::io::{self, Write};

/// A `Write` adapter that counts `write` and `flush` calls and bytes, and
/// optionally keeps the bytes. Use it for deterministic headless tests and
/// for measuring writes per frame.
#[derive(Debug, Default)]
pub struct CountingWriter<W = io::Sink> {
    inner: W,
    /// Number of `write` calls.
    pub writes: usize,
    /// Number of `flush` calls.
    pub flushes: usize,
    /// Total bytes written.
    pub bytes: usize,
}

impl CountingWriter<Vec<u8>> {
    /// A counting writer that records the bytes in memory.
    pub fn recording() -> Self {
        CountingWriter { inner: Vec::new(), writes: 0, flushes: 0, bytes: 0 }
    }

    /// Bytes recorded so far.
    pub fn data(&self) -> &[u8] {
        &self.inner
    }

    /// Take the recorded bytes, leaving the buffer empty (counters stay).
    pub fn take_data(&mut self) -> Vec<u8> {
        core::mem::take(&mut self.inner)
    }
}

impl CountingWriter<io::Sink> {
    /// A counting writer that discards the bytes.
    pub fn discarding() -> Self {
        CountingWriter { inner: io::sink(), writes: 0, flushes: 0, bytes: 0 }
    }
}

impl<W: Write> CountingWriter<W> {
    /// Wrap an existing writer.
    pub fn new(inner: W) -> Self {
        CountingWriter { inner, writes: 0, flushes: 0, bytes: 0 }
    }

    /// Reset the counters.
    pub fn reset_counts(&mut self) {
        self.writes = 0;
        self.flushes = 0;
        self.bytes = 0;
    }

    /// The wrapped writer.
    pub fn into_inner(self) -> W {
        self.inner
    }
}

impl<W: Write> Write for CountingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.writes += 1;
        self.bytes += n;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushes += 1;
        self.inner.flush()
    }
}
