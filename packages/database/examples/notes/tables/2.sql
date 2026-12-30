-- The words of the titles, for the search. Triggers keep them up to date.
create virtual table note_word using fts5 (title, content = 'note', content_rowid = 'id');
insert into note_word (note_word) values ('rebuild');
create trigger note_new after insert on note begin
  insert into note_word (rowid, title) values (new.id, new.title);
end;
create trigger note_gone after delete on note begin
  insert into note_word (note_word, rowid, title) values ('delete', old.id, old.title);
end;
