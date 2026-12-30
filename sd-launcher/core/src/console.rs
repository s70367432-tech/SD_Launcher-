//! Live console log buffer for Minecraft stdout/stderr and launcher events.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
    Stdout,
    Stderr,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp: DateTime<Utc>,
    pub level: LogLevel,
    pub message: String,
}

/// Bounded ring buffer of console log entries.
pub struct ConsoleBuffer {
    entries: VecDeque<LogEntry>,
    capacity: usize,
}

impl ConsoleBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: VecDeque::with_capacity(capacity.min(10_000)),
            capacity: capacity.max(100),
        }
    }

    pub fn push(&mut self, level: LogLevel, message: impl Into<String>) {
        if self.entries.len() >= self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(LogEntry {
            timestamp: Utc::now(),
            level,
            message: message.into(),
        });
    }

    pub fn entries(&self) -> &VecDeque<LogEntry> {
        &self.entries
    }

    pub fn search(&self, query: &str) -> Vec<&LogEntry> {
        let q = query.to_lowercase();
        self.entries
            .iter()
            .filter(|e| e.message.to_lowercase().contains(&q))
            .collect()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn export_text(&self) -> String {
        self.entries
            .iter()
            .map(|e| format!("[{}] {:?}: {}", e.timestamp.format("%H:%M:%S"), e.level, e.message))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Default for ConsoleBuffer {
    fn default() -> Self {
        Self::new(5000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_searches_and_exports() {
        let mut buf = ConsoleBuffer::new(100);
        buf.push(LogLevel::Info, "Starting Minecraft 1.20.4");
        buf.push(LogLevel::Error, "Missing library foo.jar");
        assert_eq!(buf.search("missing").len(), 1);
        let text = buf.export_text();
        assert!(text.contains("Starting Minecraft"));
        buf.clear();
        assert!(buf.entries().is_empty());
    }
}
