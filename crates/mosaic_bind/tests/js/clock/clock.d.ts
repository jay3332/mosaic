/// <reference types="node" />
export = clock;
export as namespace clock;

declare function clock(date?: clock.DateInput): clock.Clock;
declare function clock(date: clock.DateInput, format: string, strict?: boolean): clock.Clock;

declare namespace clock {
  type DateInput = string | number | Date | Clock | null | undefined;
  type Unit = 'day' | 'month' | 'year';
  type Units = 'days' | 'months' | 'years' | 'd' | 'M' | 'y';
  type Plugin<T = unknown> = (option: T, c: typeof Clock, d: typeof clock) => void;

  interface Settings {
    locale?: string;
    offset?: number;
  }

  /** A moment. */
  class Clock {
    constructor(settings?: Settings);
    isValid(): boolean;
    /** The year, as the calendar has it. */
    year(): number;
    /** Another moment, with this year. */
    year(value: number): Clock;
    /** @deprecated Say `year`. */
    years(): number;
    add(amount: number, unit?: Unit | Units): Clock;
    startOf(unit: Unit): this;
    format(template?: string): string;
    toDate(): Date;
    toJSON(): string;
    valueOf(): number;
    isBefore(date: DateInput, unit?: Unit): boolean;
    locale(): string;
    locale(preset: string | Language, object?: Partial<Language>): Clock;
  }

  interface Language {
    name: string;
    months: string[];
    /** `0` is Sunday. */
    weekStart?: number;
    ordinal?: (day: number) => string;
  }

  /** Whether it is one of ours. */
  function isClock(it: any): it is Clock;
  function unix(seconds: number): Clock;
  function extend<T = unknown>(plugin: Plugin<T>, option?: T): typeof clock;
  const VERSION: string;

  namespace duration {
    /** Milliseconds, as words. */
    function humanize(milliseconds: number, withSuffix?: boolean): string;
  }

  /** Sleeps. */
  interface sleep {
    (milliseconds: number): Promise<void>;
    /** The least that is worth it. */
    readonly least: number;
  }
  const sleep: sleep;

  enum Phase {
    Night = 0,
    Day = 1,
  }
  const enum Hidden {
    One = 1,
  }
  function phaseOf(date: Clock): Phase;
}

declare global {
  interface Date {
    toClock(): clock.Clock;
  }
}
