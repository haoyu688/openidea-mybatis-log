//! 缓存 Run / Debug 控制台最近输出，用于把 `Preparing` 与紧随其后的
//! `Parameters` 行配对（需要 `run.output` 能力，Plugin API 1.21）。
//!
//! 宿主按块（每块 ≤ 16 KiB）把程序输出推给插件，块边界可能切在行中间，
//! 所以按 runId 保留未完成的行尾，凑齐换行才入队。只留在内存里，有行数
//! 与字节上限，不写磁盘、不上传。

use std::collections::{BTreeMap, VecDeque};

/// 最多留这么多行，超出丢最旧的。
pub const MAX_LINES: usize = 3000;
/// 总字节上限，超出丢最旧的。
pub const MAX_BYTES: usize = 1024 * 1024;
/// 单行缓冲上限：一直不换行的超长输出按一行收下，避免无限增长。
const MAX_PARTIAL: usize = 64 * 1024;

#[derive(Default)]
pub struct RunBuffer {
    lines: VecDeque<String>,
    bytes: usize,
    /// 每个 run 还没遇到换行的行尾（块边界可能切开一行）。
    partial: BTreeMap<String, String>,
}

impl RunBuffer {
    /// 收到一块控制台输出（对应宿主 `run-output` 事件里的 `text`）。
    pub fn feed_chunk(&mut self, run_id: &str, text: &str) {
        if text.is_empty() {
            return;
        }
        let mut completed: Vec<String> = Vec::new();
        {
            let buf = self.partial.entry(run_id.to_string()).or_default();
            buf.push_str(text);
            while let Some(pos) = buf.find('\n') {
                completed.push(buf[..pos].trim_end_matches('\r').to_string());
                buf.drain(..=pos);
            }
            if buf.len() > MAX_PARTIAL {
                let line = std::mem::take(buf);
                completed.push(line.trim_end_matches('\r').to_string());
            }
        }
        for line in completed {
            self.push_line(line);
        }
    }

    fn push_line(&mut self, line: String) {
        self.bytes += line.len();
        self.lines.push_back(line);
        while self.lines.len() > MAX_LINES || self.bytes > MAX_BYTES {
            let Some(old) = self.lines.pop_front() else {
                break;
            };
            self.bytes = self.bytes.saturating_sub(old.len());
        }
    }

    /// 最近输出的快照（旧 → 新）。
    pub fn snapshot(&self) -> Vec<String> {
        self.lines.iter().cloned().collect()
    }

    /// `runId` 当前未以换行结束的行尾（测试与诊断用）。
    #[cfg(test)]
    pub fn pending(&self, run_id: &str) -> &str {
        self.partial.get(run_id).map(String::as_str).unwrap_or("")
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.lines.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_split_mid_line_are_rejoined() {
        let mut b = RunBuffer::default();
        b.feed_chunk("run-1", "2026-12-17 DEBUG -==>  Prep");
        assert_eq!(b.len(), 0, "没遇到换行前不算一整行");
        b.feed_chunk(
            "run-1",
            "aring: select * from t where id = ?\n==> Parameters: 1(Long)\n",
        );
        assert_eq!(b.len(), 2);
        assert_eq!(
            b.snapshot()[0],
            "2026-12-17 DEBUG -==>  Preparing: select * from t where id = ?"
        );
        assert_eq!(b.snapshot()[1], "==> Parameters: 1(Long)");
        assert_eq!(b.pending("run-1"), "");
    }

    #[test]
    fn crlf_and_partial_tail_are_handled() {
        let mut b = RunBuffer::default();
        b.feed_chunk("run-1", "a\r\nb\r\nc");
        assert_eq!(b.snapshot(), vec!["a", "b"]);
        assert_eq!(b.pending("run-1"), "c");
    }

    #[test]
    fn separate_runs_keep_separate_partials() {
        let mut b = RunBuffer::default();
        b.feed_chunk("run-1", "one-");
        b.feed_chunk("run-2", "two\n");
        b.feed_chunk("run-1", "end\n");
        assert_eq!(b.snapshot(), vec!["two", "one-end"]);
    }

    #[test]
    fn buffer_is_bounded() {
        let mut b = RunBuffer::default();
        for i in 0..(MAX_LINES + 50) {
            b.feed_chunk("run-1", &format!("line {i}\n"));
        }
        assert_eq!(b.len(), MAX_LINES);
        assert_eq!(b.snapshot()[0], "line 50");
    }

    #[test]
    fn oversized_line_without_newline_is_flushed() {
        let mut b = RunBuffer::default();
        b.feed_chunk("run-1", &"x".repeat(MAX_PARTIAL + 10));
        assert_eq!(b.len(), 1);
        assert_eq!(b.pending("run-1"), "");
    }
}
