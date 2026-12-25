
// `n.text()` for whole numbers in English, the only text in somebody's language that the programs have. The real one belongs to the part of
// the runtime that is written in Rust, which these programs don't need for anything else.
mos_str mos_number_text(mos_str number, mos_str tag, mos_str languages) {
  (void)tag;
  (void)languages;
  char text[32]; // 20 digits, a sign and 6 commas
  uint32_t count = 0;
  for (uint32_t i = 0; i < number->bytes; i++) {
    uint32_t left = number->bytes - i - 1;
    text[count++] = number->text[i];
    if (left > 0 && left % 3 == 0 && number->text[i] != '-') text[count++] = ',';
  }
  return mos_str_ascii(text, count);
}
