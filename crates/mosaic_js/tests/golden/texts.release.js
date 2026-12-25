const main_label = text => {
  const size = textSize(
    text,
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
    200,
    2,
  );
  return size.$width + 'px by ' + size.$height + 'px in ' + size.$lines + ' lines';
};

const main_natural = text => textSize(
  text,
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
  undefined,
  0,
).$width;

export { main_label, main_natural };
