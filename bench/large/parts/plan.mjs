// What measure.mjs does in the generated files: the same steps in both languages.

export function plan({ count, areas, features }) {
  const f = features[0]
  const last = features.at(-1)
  const first = areas[0]
  const mos = (feature, kind) => `src/${feature.area.snake}/${feature.many.snake}/${feature.snake}_${kind}.mos`
  const slint = (feature, kind) => `ui/${feature.area.kebab}/${feature.many.kebab}/${feature.kebab}-${kind}.slint`
  // No component has this text by itself.
  const about = 'Changed by hand a moment ago'
  // How many components set the title of a panel themselves: that is what renaming it has to change.
  const panels = features.flatMap(({ kinds }) => kinds.filter((kind) => ['details', 'editor', 'history', 'chart', 'legend', 'screen'].includes(kind)))
  return {
    count,
    first: first.Title,
    mosaic: {
      folder: 'mosaic',
      language: 'mosaic',
      // A text that is on the first page, in the component at the end of the chain: only its area uses it.
      end: { file: mos(f, 'screen'), from: f.about, to: about },
      // The color of all small print. Nearly every component has some, or uses one that has.
      common: { file: 'src/shared/caption.mos', from: 'color.text_muted', to: 'color.accent' },
      typo: { file: mos(f, 'screen'), from: 'on search(value) => query = value', to: 'on search(value) => queryx = value', says: 'queryx' },
      common_typo: { file: 'src/shared/caption.mos', from: 'color.text_muted', to: 'color.text_mutedx', says: 'text_mutedx' },
      // One more letter in the name of a component, which is right by itself but not for those that use it.
      elsewhere: { file: 'src/shared/caption.mos', from: 'export component Caption', to: 'export component Captionx', other: 'src/shared/value_bar.mos', says: 'Caption' },
      complete: { file: mos(f, 'row'), from: `label: ${f.word}.title,`, to: `label: ${f.word}.,`, skip: `label: ${f.word}.`.length, finds: ['title', 'owner', 'amount', 'urgent'] },
      rename: { file: 'src/shared/panel.mos', text: 'property title', skip: 'property t'.length, to: 'heading', files: panels.length + 1 },
      definition: { file: mos(f, 'screen'), text: `${f.Type}List(`, skip: 3, target: mos(f, 'list') },
      // A mistake in a file that nobody opened.
      hidden: { file: mos(last, 'actions'), from: 'on clicked => finish()', to: 'on clicked => finishx()', says: 'finishx' },
    },
    slint: {
      folder: 'slint',
      language: 'slint',
      end: { file: slint(f, 'screen'), from: f.about, to: about },
      common: { file: 'ui/shared/caption.slint', from: 'Theme.text-muted', to: 'Theme.accent' },
      typo: { file: slint(f, 'screen'), from: 'root.query = value', to: 'root.queryx = value', says: 'queryx' },
      common_typo: { file: 'ui/shared/caption.slint', from: 'Theme.text-muted', to: 'Theme.text-mutedx', says: 'text-mutedx' },
      elsewhere: { file: 'ui/shared/caption.slint', from: 'export component Caption', to: 'export component Captionx', other: 'ui/shared/value-bar.slint', says: 'Caption' },
      complete: { file: slint(f, 'row'), from: `accessible-label: ${f.word}.title;`, to: `accessible-label: ${f.word}.;`, skip: `accessible-label: ${f.word}.`.length, finds: ['title', 'owner', 'amount', 'urgent'] },
      rename: { file: 'ui/shared/panel.slint', text: 'in property <string> title', skip: 'in property <string> t'.length, to: 'heading', files: panels.length + 1 },
      definition: { file: slint(f, 'screen'), text: `${f.Type}List {`, skip: 3, target: slint(f, 'list') },
      hidden: { file: slint(last, 'actions'), from: 'root.finish();', to: 'root.finishx();', says: 'finishx' },
    },
  }
}
