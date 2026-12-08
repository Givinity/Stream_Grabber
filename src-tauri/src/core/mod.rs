//! Runtime orchestration for downloads.

pub mod metadata;
pub mod queue;
pub mod runner;

pub use metadata::{fetch_metadata, fetch_metadata_with_options, MetadataOptions};
pub use queue::{QueueError, QueueManager, QueueSnapshot};
pub use runner::{
    parse_line, run_download, run_download_with_cancel, run_download_with_cancel_options,
    ProgressParseError, ProgressThrottler, RunnerError, RunnerEvent, RunnerOptions, RunnerStop,
};
