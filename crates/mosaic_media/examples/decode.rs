//! Writes the samples of a sound file as numbers of 32 bits: `decode <file> [<output>]`.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let file = args.next().ok_or("which file?")?;
    let mut decoder = mosaic_media::Decoder::open(File::open(file)?)?;
    let mut output = args
        .next()
        .map(File::create)
        .transpose()?
        .map(BufWriter::new);
    println!("{:?}", decoder.info());
    let start = Instant::now();
    let mut samples = vec![0.0; 4096];
    let mut count = 0;
    loop {
        let read = decoder.read(&mut samples)?;
        if read == 0 {
            break;
        }
        count += read;
        if let Some(output) = &mut output {
            for sample in &samples[..read] {
                output.write_all(&sample.to_le_bytes())?;
            }
        }
    }
    println!("{count} samples in {:?}", start.elapsed());
    Ok(())
}
