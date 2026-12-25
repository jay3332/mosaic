// The class for `platform.mos`. It writes down all that it is told.
export default class {
  constructor(element, properties, send) {
    window.heard ||= [];
    Object.assign(this, { element, send, name: 'meter' + properties.amount, level: properties.amount });
    this.hear('new', properties);
    element.textContent = properties.amount;
    element.onclick = event => event.shiftKey ? send('leave') : event.altKey ? send('nonsense') : send('move', this.level + 5);
  }
  hear(what, properties) {
    heard.push([this.name, what, properties, this.element.isConnected]);
  }
  update(properties) {
    this.hear('update', properties);
    if ('amount' in properties) this.element.textContent = this.level = properties.amount;
    // From inside of a change: another turn after this one.
    if (properties.amount === 11) this.send('move', 100);
  }
  measure(width) {
    return { natural: 120, least: 60, height: 30 + this.level % 10, baseline: 20 };
  }
  remove() {
    this.hear('remove');
  }
}
