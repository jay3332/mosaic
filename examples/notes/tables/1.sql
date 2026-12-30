create table note (
  id integer primary key,
  title text not null check (title <> ''),
  done boolean not null default false,
  made text not null
);
