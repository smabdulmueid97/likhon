//! cargo run -p likhon-core --features whisper --example transcribe -- <model> <file> <language>
use likhon_core::transcribe::{transcribe_file, CancelToken, TranscribeRequest};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (model, file, language) = (&args[1], &args[2], args.get(3).map(|s| s.as_str()));
    let request = TranscribeRequest::new(file, language, model);
    let segments = transcribe_file(
        &request,
        Box::new(|p| eprintln!("progress {p}%")),
        &CancelToken::new(),
    )
    .expect("transcribe failed");
    for s in segments {
        println!("[{} - {}] {}", s.start_ms, s.end_ms, s.text);
    }
}
