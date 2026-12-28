const main_label = text => {
  const fonts = 0;
  const size = measure(
    {
      $family: 'system',
      $size: 14,
      $line: 24,
      $weight: 400,
      $tracking: 0,
      $italic: false,
      $tabular: false,
      $ligatures: true,
    },
    text,
    200,
    2,
    fonts,
  );
  return size.$width + 'px by ' + size.$height + 'px in ' + size.$lines + ' lines';
};

const main_natural = text => {
  const fonts = 0;
  return measure(
    {
      $family: 'Inter',
      $size: 16,
      $line: 24,
      $weight: 600,
      $tracking: 0,
      $italic: false,
      $tabular: false,
      $ligatures: true,
    },
    text,
    undefined,
    0,
    fonts,
  ).$width;
};

const measure = (self, text, width, max_lines, fonts) => textSize(text, self, width, max_lines);

export { main_label, main_natural };
