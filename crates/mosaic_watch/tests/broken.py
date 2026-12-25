"""Breaks the crate in one place after the other and says whether a test finds it: python3 broken.py <crate> <target> [build] [run]"""
import concurrent.futures, json, os, re, shutil, subprocess, sys, time

crate, target = map(os.path.abspath, sys.argv[1:3])
system = {'linux': 'linux', 'darwin': 'macos', 'win32': 'windows'}[sys.platform]
LIB, FOLLOW, OWN = 'src/lib.rs', 'src/follow.rs', f'src/system/{system}.rs'
ALL = [
    ('told is lost when it is woken', LIB, 'if last.is_none() && std::mem::take(&mut self.is_woken)', 'if std::mem::take(&mut self.is_woken)'),
    ('hidden files count', LIB, 'starts_with(b".")', 'starts_with(b"..")'),
    ('links lead nowhere', FOLLOW, '                rest.extend(names);\n', '                drop(names);\n'),
    ('links in folders are left out', FOLLOW, 'else if kind.is_symlink() &&', 'else if kind.is_symlink() && false &&'),
    ('folders in folders are left out', FOLLOW, 'open.push((folder.join(name), there));', '_ = (folder.join(name), there);'),
    ('.. is left out', FOLLOW, '            folder.pop();\n', ''),
]
OF = {
    'linux': [
        ('IN_MODIFY', OWN, 'const ENTRIES: u32 = libc::IN_MODIFY\n    | libc::IN_CLOSE_WRITE', 'const ENTRIES: u32 = libc::IN_CLOSE_WRITE'),
        ('IN_CLOSE_WRITE', OWN, 'libc::IN_MODIFY\n    | libc::IN_CLOSE_WRITE', 'libc::IN_MODIFY'),
        ('IN_ATTRIB', OWN, '    | libc::IN_ATTRIB\n', ''),
        ('IN_CREATE', OWN, '    | libc::IN_CREATE\n', ''),
        ('IN_DELETE', OWN, '    | libc::IN_DELETE\n', ''),
        ('IN_MOVED_FROM', OWN, '    | libc::IN_MOVED_FROM\n', ''),
        ('IN_MOVED_TO', OWN, '    | libc::IN_MOVED_FROM\n    | libc::IN_MOVED_TO;', '    | libc::IN_MOVED_FROM;'),
        ('IN_MOVE_SELF', OWN, 'libc::IN_MOVE_SELF | libc::IN_DELETE_SELF;', 'libc::IN_DELETE_SELF;'),
        ('a queue that ran over', OWN, 'if what & libc::IN_Q_OVERFLOW != 0 {\n            told.add_all();\n            return true;', 'if what & libc::IN_Q_OVERFLOW != 0 {\n            return false;'),
        ('a queue that ran over, without following again', OWN, 'if what & libc::IN_Q_OVERFLOW != 0 {\n            told.add_all();\n            return true;', 'if what & libc::IN_Q_OVERFLOW != 0 {\n            told.add_all();\n            return false;'),
        ('follows again', OWN, 'if must_follow {\n            self.follow_again();', 'if must_follow {'),
        ('gives watches back', OWN, 'unsafe { libc::inotify_rm_watch(queue.as_raw_fd(), number as _) };', '_ = (queue, number);'),
        ('forgets a watch that is gone', OWN, '            self.numbers.remove(&folder.path);\n            self.folders.remove(&number);\n', ''),
        ('everything is local', OWN, '!is_known || LOCAL.contains(&(about.f_type as u32))', 'true || !is_known || LOCAL.contains(&(about.f_type as u32))'),
        ('nothing is local', OWN, '!is_known || LOCAL.contains(&(about.f_type as u32))', 'false && is_known && LOCAL.contains(&(about.f_type as u32))'),
        ('a new link', OWN, 'matters && (is_folder || is_there && is_link())', 'matters && (is_folder || is_there && is_link() && false)'),
        ('a time that is cut off', OWN, 'limit.as_micros().div_ceil(1000)', '(limit.as_micros() / 1000)'),
        ('the bell rings on', OWN, 'unsafe { libc::read(bell.as_raw_fd(), (&raw mut count).cast(), 8) };', '_ = (bell, &mut count);'),
        ('the bell is silent', OWN, 'unsafe { libc::write(bell.as_raw_fd(), (&raw const one).cast(), 8) };', '_ = (bell, one);'),
        ('entries of one place', OWN, 'if !places.iter().any(|other| other.path == place.path) {\n                places.push(place.clone());', 'if places.is_empty() {\n                places.push(place.clone());'),
        ('counts is not asked', OWN, 'if is_folder || (place.counts)(&path) {', 'if true || is_folder || (place.counts)(&path) {'),
    ],
    'macos': [
        ('the first message comes late', OWN, '0x2 | 0x4 | 0x10;', '0x4 | 0x10;'),
        ('folders above', OWN, '0x2 | 0x4 | 0x10;', '0x2 | 0x10;'),
        ('messages about files', OWN, '0x2 | 0x4 | 0x10;', '0x2 | 0x4;'),
        ('something else at a root', OWN, '0x8 | ROOT | 0x40', '0x8 | 0x40'),
        ('messages from before', OWN, 'if what & BEFORE_IS_DONE != 0 {\n            return false;', 'if what & BEFORE_IS_DONE != 0 && false {\n            return false;'),
        ('a new link', OWN, 'must_follow |= what & IS_LINK != 0 || is_itself && is_folder;', 'must_follow |= is_itself && is_folder;'),
        ('a place that becomes a folder', OWN, 'must_follow |= what & IS_LINK != 0 || is_itself && is_folder;', 'must_follow |= what & IS_LINK != 0;'),
        ('links are not followed', OWN, '            self.follow_link(path);\n            return;', '            return;'),
        ('follows again', OWN, 'if must_follow && self.follow_again() {', 'if must_follow && false && self.follow_again() {'),
        ('a stream that stays when its root is gone', OWN, '            self.stream = None;\n            return true;', '            return true;'),
        ('one file is one file', OWN, '&& own.clone().all(Root::is_same_file);', '&& false && own.clone().all(Root::is_same_file);'),
        ('a share is not given back', OWN, 'unsafe { Arc::decrement_strong_count(bell.cast::<Arrived>()) };', '_ = bell;'),
        ('a share is given back twice', OWN, 'unsafe { Arc::increment_strong_count(bell.cast::<Arrived>()) };', '_ = bell;'),
        ('the disk spells it', OWN, '            path = found;\n', '            drop(found);\n'),
        ('real folders at the top', OWN, 'path: fs::canonicalize(folder).unwrap_or_else(|_| folder.to_owned()),', 'path: folder.to_owned(),'),
        ('everything is local', OWN, '!is_known || about.f_flags & libc::MNT_LOCAL as u32 != 0', 'true || !is_known || about.f_flags & libc::MNT_LOCAL as u32 != 0'),
        ('nothing is local', OWN, '!is_known || about.f_flags & libc::MNT_LOCAL as u32 != 0', 'false && !is_known && about.f_flags & libc::MNT_LOCAL as u32 != 0'),
        ('the bell is silent', OWN, 'self.0.signal(RUNG);', '_ = RUNG;'),
        ('counts is not asked', OWN, 'if !is_folder && !(root.place.counts)(&path) {', 'if !is_folder && !(root.place.counts)(&path) && false {'),
        ('a link that is gone', OWN, 'libc::NOTE_DELETE | libc::NOTE_RENAME | libc::NOTE_REVOKE;', 'libc::NOTE_REVOKE;'),
        ('lost messages', OWN, 'messages.push((PathBuf::new(), ANYTHING));', ''),
    ],
    'windows': [
        ('LAST_WRITE', OWN, '    | FILE_NOTIFY_CHANGE_SIZE\n    | FILE_NOTIFY_CHANGE_LAST_WRITE;', '    | FILE_NOTIFY_CHANGE_SIZE;'),
        ('SIZE', OWN, '    | FILE_NOTIFY_CHANGE_SIZE\n    | FILE_NOTIFY_CHANGE_LAST_WRITE;', '    | FILE_NOTIFY_CHANGE_LAST_WRITE;'),
        ('FILE_NAME', OWN, 'const WHAT: u32 = FILE_NOTIFY_CHANGE_FILE_NAME\n    | FILE_NOTIFY_CHANGE_DIR_NAME', 'const WHAT: u32 = FILE_NOTIFY_CHANGE_DIR_NAME'),
        ('DIR_NAME', OWN, 'const WHAT: u32 = FILE_NOTIFY_CHANGE_FILE_NAME\n    | FILE_NOTIFY_CHANGE_DIR_NAME', 'const WHAT: u32 = FILE_NOTIFY_CHANGE_FILE_NAME'),
        ('another folder with the same name', OWN, 'others.iter().for_each(|path| self.leave_all(path));', 'drop(others);'),
        ('more than there is room for', OWN, 'let mut must_follow = length == 0;', 'let mut must_follow = length == 0 && false;'),
        ('names for old programs', OWN, '    if has_short_name(&name) {', '    if has_short_name(&name) && false {'),
        ('upper and lower case', OWN, 'name.to_string_lossy().to_lowercase().into()', 'name.to_string_lossy().into_owned().into()'),
        ('folders above', OWN, 'let mut must_follow = self.above.contains(&own_name);', 'let mut must_follow = self.above.contains(&own_name) && false;'),
        ('a folder that is gone', OWN, '                told.add_perhaps(there);\n', '                drop(there);\n'),
        ('a folder that says that something in it is new', OWN, 'if is_folder && what == FILE_ACTION_MODIFIED {', 'if is_folder && what == FILE_ACTION_MODIFIED && false {'),
        ('follows again', OWN, 'if must_follow {\n            self.follow_again();', 'if must_follow {'),
        ('asks again', OWN, 'if folder.ask() {\n                // More', 'if true || folder.ask() {\n                // More'),
        ('a folder that was deleted', OWN, '        told.add_all();\n        true\n    }\n}\n\nimpl Drop for System', '        false\n    }\n}\n\nimpl Drop for System'),
        ('everything is local', OWN, 'LOCAL.contains(&unsafe { GetDriveTypeW(root.as_ptr()) })', 'true || LOCAL.contains(&unsafe { GetDriveTypeW(root.as_ptr()) })'),
        ('nothing is local', OWN, 'LOCAL.contains(&unsafe { GetDriveTypeW(root.as_ptr()) })', 'false && LOCAL.contains(&unsafe { GetDriveTypeW(root.as_ptr()) })'),
        ('the bell is silent', OWN, 'unsafe { PostQueuedCompletionStatus(port.0, 0, RUNG, null()) };', '_ = port;'),
        ('counts is not asked', OWN, 'if is_folder || (place.counts)(&there) {', 'if true || is_folder || (place.counts)(&there) {'),
        ('entries of one place', OWN, 'if !places.iter().any(|other| other.path == place.path) {\n                places.push(place.clone());', 'if places.is_empty() {\n                places.push(place.clone());'),
        ('a time that is cut off', OWN, 'u32::try_from(limit.as_micros().div_ceil(1000));', 'u32::try_from(limit.as_micros() / 1000);'),
        ('messages after the first', OWN, 'self.rest = all.get(next as usize / 4..);', 'self.rest = None;'),
    ],
}


def built(name):
    """The program with the tests, as the crate is now, or what the compiler says."""
    command = ['cargo', 'test', '-p', 'mosaic_watch', '--lib', '--no-run', '--message-format=json', '--target-dir', target]
    env = {k: v for k, v in os.environ.items() if not k.startswith('CARGO_') or k in ('CARGO_HOME', 'CARGO_INCREMENTAL', 'CARGO_PROFILE_DEV_DEBUG')}
    done = subprocess.run(command, cwd=crate, env=env, capture_output=True)
    said = done.stdout.decode('utf-8', 'replace')
    made = [json.loads(line) for line in said.splitlines() if line.startswith('{')]
    program = [m['executable'] for m in made if m.get('executable') and m['target']['name'] == 'mosaic_watch']
    if done.returncode or not program:
        texts = [m['message']['rendered'] for m in made if m.get('message', {}).get('level') == 'error']
        return None, ''.join(texts)[-1500:] or done.stderr.decode('utf-8', 'replace')[-1500:]
    copy = os.path.join(kept, name + ('.exe' if system == 'windows' else ''))
    shutil.copy2(program[0], copy)
    return copy, ''


def tests(program, limit=240):
    start, out = time.time(), open(program + '.txt', 'w+b')
    child = subprocess.Popen([program, '--test-threads=4'], cwd=crate, stdout=out, stderr=out)
    try:
        code = child.wait(limit)
    except subprocess.TimeoutExpired:
        code = 'no end'
        child.kill()
        child.wait()
    out.seek(0)
    said = out.read().decode('utf-8', 'replace')
    out.close()
    failed = sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED', said, re.M)))
    if code == 'no end':
        failed.append('without an end')
    return code, [f.replace('tests::', '') for f in failed], said, time.time() - start


def build_all():
    jobs = [(f'{i:02}-as-it-is', 'as it is', built(f'{i:02}-as-it-is')) for i in range(3)]
    for i, (name, file, old, new) in enumerate(ALL + OF[system]):
        path = os.path.join(crate, *file.split('/'))
        text = open(path, encoding='utf-8', newline='').read()
        ending = '\r\n' if '\r\n' in text else '\n'
        old, new = old.replace('\n', ending), new.replace('\n', ending)
        if text.count(old) != 1:
            print(f'{name}: this text is there {text.count(old)} times', flush=True)
            continue
        try:
            open(path, 'w', encoding='utf-8', newline='').write(text.replace(old, new))
            jobs.append((f'{i + 10}', name, built(f'{i + 10}')))
        finally:
            open(path, 'w', encoding='utf-8', newline='').write(text)
    json.dump(jobs, open(os.path.join(kept, 'jobs.json'), 'w'))
    print(f'{len(jobs)} programs', flush=True)


def run_all():
    jobs = json.load(open(os.path.join(kept, 'jobs.json')))
    counts = {True: 0, False: 0}

    def one(job):
        _, name, (program, said) = job
        if not program:
            return name, None, said
        return (name, *tests(program)[:4])
    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        for result in pool.map(one, jobs):
            name, code, *rest = result
            if code is None:
                print(f'{name}: does not compile\n{rest[0]}', flush=True)
                continue
            failed, said, took = rest
            if name == 'as it is':
                print(f'as it is: exit {code} {failed} ({took:.0f} s)' + ('' if code == 0 else said[-3000:]), flush=True)
                continue
            counts[code != 0] += 1
            how = ', '.join(failed) or f'exit {code} {said[-300:]}'
            print(f'NOT FOUND: {name} ({took:.0f} s)' if code == 0 else f'found: {name}: by {how} ({took:.0f} s)', flush=True)
    print(f'{counts[True]} found, {counts[False]} not found')


kept = target + '-kept'
os.makedirs(kept, exist_ok=True)
for step in sys.argv[3:] or ['build', 'run']:
    {'build': build_all, 'run': run_all}[step]()
