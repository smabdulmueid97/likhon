# Test clips

`en.mp3`, 4.6 seconds. Generated speech, made with the ffmpeg
flite filter, voice slt. Text: "Hello world. This is a test of
offline subtitles for Bangla and Arabic." No human speaker, no
licence claim on the generated audio.

`bn.mp3`, 5.9 seconds. Four Bangla words joined with short
silence: বাজে, আসা, অংশ, বসা. Each word is a Lingua Libre
pronunciation recording by Titodutta from Wikimedia Commons,
released under CC0 1.0. Source files follow the pattern
LL-Q9610 (ben)-Titodutta-WORD.wav on commons.wikimedia.org.
CC0 needs no attribution. This note keeps the source honest.

The Whisper tiny model is not in this folder and not in git.
CI downloads it with scripts/download-model.sh and checks its
SHA256 before any transcription test runs.

`sample.srt` and `sample.vtt`, T5 subtitle fixtures. Same 3 cues
in both files, Bangla with a virama and zero width joiner,
Arabic with a number and an English word, and a 2 line mixed
cue. Written for this repo, no outside source.
