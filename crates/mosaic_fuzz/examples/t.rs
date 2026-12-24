fn main() {
    let text = std::env::args().nth(1).unwrap();
    let own = mosaic_fuzz::grammar::tokens(&text);
    let all = mosaic_syntax::lex(Default::default(), &text).tokens;
    for (a, b) in own.unwrap().iter().zip(&all) {
        println!("{a:?}   {b:?}");
    }
}
