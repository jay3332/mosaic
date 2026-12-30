// What a page may do with the package by its types, and what not.
import type { BooksPick, BooksReview, BookList } from './books';

const review = document.querySelector('books-review')!, list: BookList = document.createElement('book-list');
review.title = 'Emma', review.stars = 4;
review.addEventListener('rate', e => { review.stars = e.detail });
review.addEventListener('error', e => { e.detail.code.toUpperCase() });
review.addEventListener('keydown', e => { e.key });
review.addEventListener('something else', () => {});
list.books = [{ name: 'Emma', pages: 474 }, { name: 'Persuasion' }];
list.isNew = true, list.size = 'large', list.copies = 3n, list.note = null, list.tags = new Set(['a']), list.prices = new Map([['a', 1.5]]), list.place = [3, 'x'], list.count = undefined;
list.addEventListener('choose', e => { const { book, at } = e.detail; book.name.length + at });
list.addEventListener('click', e => { const nothing: null = e.detail });
const pick: BooksPick = document.createElement('books-pick'), other: BooksReview = review;
// @ts-expect-error
review.stars = '4';
// @ts-expect-error
list.size = 'huge';
// @ts-expect-error
list.copies = 3;
// @ts-expect-error
list.books = [{ pages: 3 }];
// @ts-expect-error
pick.stars = 3;
