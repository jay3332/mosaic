// Tokens that need more than a regular expression: ends of statements at line breaks, string text, nested block
// comments, doc comment text, `<` that opens type arguments, and contextual keywords used as names.
//
// The scanner has no state. Every decision comes from the text ahead.

#include "tree_sitter/parser.h"

#include <string.h>
#include <wctype.h>

enum TokenType {
    LINE_BREAK,
    STRING_TEXT,
    MULTILINE_STRING_TEXT,
    RAW_STRING,
    RAW_MULTILINE_STRING,
    INTERPOLATION_OPEN,
    BLOCK_COMMENT_REST,
    DOC_TEXT,
    TYPE_ARGUMENTS_OPEN,
    WORD_NAME,
    MEMBER_NAME,
    RECOVERING,
};

static inline void advance(TSLexer *lexer) { lexer->advance(lexer, false); }
static inline void skip(TSLexer *lexer) { lexer->advance(lexer, true); }

static inline bool is_break(int32_t c) { return c == '\n' || c == '\r'; }

// What is no letter outside of ASCII: signs, punctuation, arrows and shapes, their forms for East Asian text, and emoji.
static const int32_t NO_LETTERS[][2] = {
    {0x80, 0xa9},     {0xab, 0xb4},     {0xb6, 0xb9},     {0xbb, 0xbf},     {0xd7, 0xd7},
    {0xf7, 0xf7},     {0x2000, 0x2bff}, {0x3000, 0x3004}, {0x3008, 0x3020}, {0xe000, 0xf8ff},
    {0xff00, 0xff20}, {0xff3b, 0xff40}, {0xff5b, 0xff65}, {0x1f000, 0x1faff},
};

// `iswalpha` knows the others only if the program has set a locale.
static bool is_other_letter(int32_t c) {
    for (size_t i = 0; i < sizeof(NO_LETTERS) / sizeof(NO_LETTERS[0]); i++) {
        if (c >= NO_LETTERS[i][0] && c <= NO_LETTERS[i][1]) {
            return false;
        }
    }
    return c > 0x7f;
}

static inline bool is_name_start(int32_t c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_' || is_other_letter(c);
}

static inline bool is_name_part(int32_t c) { return is_name_start(c) || (c >= '0' && c <= '9'); }

// The rest of a comment after its `/*`. Comments nest. One that is never closed takes the rest of the file.
static void skip_block_comment(TSLexer *lexer) {
    unsigned depth = 1;
    while (depth > 0 && !lexer->eof(lexer)) {
        int32_t c = lexer->lookahead;
        advance(lexer);
        if (c == '*' && lexer->lookahead == '/') {
            advance(lexer);
            depth--;
        } else if (c == '/' && lexer->lookahead == '*') {
            advance(lexer);
            depth++;
        }
    }
}

// `///` text up to and including the line break, which Markdown needs.
static bool scan_doc_text(TSLexer *lexer) {
    while (!lexer->eof(lexer) && !is_break(lexer->lookahead)) {
        advance(lexer);
    }
    if (lexer->lookahead == '\r') {
        advance(lexer);
    }
    if (lexer->lookahead == '\n') {
        advance(lexer);
    }
    lexer->mark_end(lexer);
    lexer->result_symbol = DOC_TEXT;
    return true;
}

// Brackets and strings deeper than this in an interpolation are not matched.
#define MAX_DEPTH 64

static bool skip_code(TSLexer *lexer, int32_t close, bool multiline, unsigned depth);

// What `skip_raw_string` found.
enum Raw {
    NOT_RAW,
    RAW_ON_LINE,
    RAW_OVER_LINES,
};

// After `hashes` times `#`, or none yet: moves past `#"…"#` or `#"""…"""#`, which may have more `#` on both sides. One that isn't closed ends with its line
// or the file.
static enum Raw skip_raw_string(TSLexer *lexer, unsigned hashes) {
    while (lexer->lookahead == '#') {
        advance(lexer);
        hashes++;
    }
    unsigned quotes = 0;
    while (quotes < 3 && lexer->lookahead == '"') {
        advance(lexer);
        quotes++;
    }
    if (hashes == 0 || quotes == 0) {
        return NOT_RAW;
    }
    bool multiline = quotes == 3;
    // Of `#""#`, the second quote may close the string already.
    unsigned found = quotes == 2 ? 1 : 0;
    unsigned needed = multiline ? 3 : 1;
    while (!lexer->eof(lexer) && (multiline || !is_break(lexer->lookahead))) {
        if (lexer->lookahead == '#' && found >= needed) {
            unsigned closing = 0;
            while (closing < hashes && lexer->lookahead == '#') {
                advance(lexer);
                closing++;
            }
            if (closing == hashes) {
                break;
            }
            found = 0;
            continue;
        }
        found = lexer->lookahead == '"' ? found + 1 : 0;
        advance(lexer);
    }
    return multiline ? RAW_OVER_LINES : RAW_ON_LINE;
}

// After an opening quote: moves past the string. False when it isn't closed on its line.
static bool skip_string(TSLexer *lexer, unsigned depth) {
    while (!lexer->eof(lexer) && !is_break(lexer->lookahead)) {
        int32_t c = lexer->lookahead;
        advance(lexer);
        if (c == '"') {
            return true;
        }
        if (c == '\\') {
            advance(lexer);
        } else if (c == '$' && lexer->lookahead == '{') {
            advance(lexer);
            if (!skip_code(lexer, '}', false, depth)) {
                return false;
            }
        }
    }
    return false;
}

// After an opening `'`: moves past the character. False when it isn't closed on its line.
static bool skip_character(TSLexer *lexer) {
    while (!lexer->eof(lexer) && !is_break(lexer->lookahead)) {
        int32_t c = lexer->lookahead;
        advance(lexer);
        if (c == '\'') {
            return true;
        }
        if (c == '\\') {
            advance(lexer);
        }
    }
    return false;
}

// After an opening bracket: moves past the one that closes it. False when there is none, on the same line unless
// `multiline`, or when another kind of bracket is closed first.
static bool skip_code(TSLexer *lexer, int32_t close, bool multiline, unsigned depth) {
    if (depth == MAX_DEPTH) {
        return false;
    }
    while (!lexer->eof(lexer) && (multiline || !is_break(lexer->lookahead))) {
        int32_t c = lexer->lookahead;
        advance(lexer);
        bool closed = true;
        switch (c) {
            case '{':
                closed = skip_code(lexer, '}', multiline, depth + 1);
                break;
            case '(':
                closed = skip_code(lexer, ')', multiline, depth + 1);
                break;
            case '[':
                closed = skip_code(lexer, ']', multiline, depth + 1);
                break;
            case '"':
                closed = skip_string(lexer, depth + 1);
                break;
            case '\'':
                closed = skip_character(lexer);
                break;
            case '/':
                if (lexer->lookahead == '*') {
                    advance(lexer);
                    skip_block_comment(lexer);
                } else if (lexer->lookahead == '/') {
                    while (!lexer->eof(lexer) && !is_break(lexer->lookahead)) {
                        advance(lexer);
                    }
                }
                break;
            case '#':
                // The first one is behind already.
                if (lexer->lookahead == '#' || lexer->lookahead == '"') {
                    enum Raw raw = skip_raw_string(lexer, 1);
                    closed = raw == RAW_ON_LINE || (raw == RAW_OVER_LINES && multiline);
                }
                break;
            case '}':
            case ')':
            case ']':
                return c == close;
            default:
                break;
        }
        if (!closed) {
            return false;
        }
    }
    return false;
}

// Text of a string up to its end, an escape or an interpolation, or the `${` of an interpolation. A `${` that nothing
// closes is text, so that a string being typed ends where it should.
static bool scan_string_text(TSLexer *lexer, bool multiline) {
    bool found = false;
    enum TokenType text = multiline ? MULTILINE_STRING_TEXT : STRING_TEXT;
    if (lexer->lookahead == '$') {
        advance(lexer);
        if (is_name_start(lexer->lookahead)) {
            return false;
        }
        if (lexer->lookahead == '{') {
            advance(lexer);
            lexer->mark_end(lexer);
            lexer->result_symbol = skip_code(lexer, '}', multiline, 0) ? INTERPOLATION_OPEN : text;
            return true;
        }
        found = true;
    }
    for (;;) {
        lexer->mark_end(lexer);
        int32_t c = lexer->lookahead;
        if (lexer->eof(lexer) || c == '\\' || (is_break(c) && !multiline)) {
            break;
        }
        if (c == '"') {
            if (!multiline) {
                break;
            }
            // Fewer than three quotes are text.
            unsigned quotes = 0;
            while (quotes < 3 && lexer->lookahead == '"') {
                advance(lexer);
                quotes++;
            }
            if (quotes == 3) {
                break;
            }
        } else {
            advance(lexer);
            if (c == '$' && (lexer->lookahead == '{' || is_name_start(lexer->lookahead))) {
                break;
            }
        }
        found = true;
    }
    lexer->result_symbol = text;
    return found;
}

// `<` right after a name opens type arguments when nothing but a list of types stands before its `>`, and `(` or `{`
// follows that: `parse<List<int>>("4")`. Otherwise it compares.
static bool scan_type_arguments_open(TSLexer *lexer) {
    advance(lexer);
    lexer->mark_end(lexer);
    unsigned angles = 1;
    unsigned parens = 0;
    bool empty = true;
    while (angles > 0) {
        int32_t c = lexer->lookahead;
        if (is_name_start(c)) {
            while (is_name_part(lexer->lookahead)) {
                advance(lexer);
            }
            empty = false;
            continue;
        }
        switch (c) {
            case ' ':
            case '\t':
            case '\n':
            case '\r':
            case ',':
            case '.':
            case '?':
                break;
            case '<':
                angles++;
                break;
            case '>':
                angles--;
                break;
            case '(':
                parens++;
                break;
            case ')':
                if (parens == 0) {
                    return false;
                }
                parens--;
                break;
            case '-':
                advance(lexer);
                if (lexer->lookahead != '>') {
                    return false;
                }
                break;
            default:
                return false;
        }
        advance(lexer);
    }
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
        advance(lexer);
    }
    lexer->result_symbol = TYPE_ARGUMENTS_OPEN;
    return !empty && parens == 0 && (lexer->lookahead == '(' || lexer->lookahead == '{');
}

#define WORD_SIZE 12

// Reads a word. One that is too long for `word` is no keyword and leaves it empty.
static void read_word(TSLexer *lexer, char word[WORD_SIZE]) {
    unsigned length = 0;
    while (is_name_part(lexer->lookahead)) {
        if (length < WORD_SIZE) {
            word[length] = lexer->lookahead < 0x80 ? (char)lexer->lookahead : '?';
        }
        length++;
        advance(lexer);
    }
    word[length < WORD_SIZE ? length : 0] = '\0';
}

static bool is_any_of(const char *word, const char *const *words, size_t count) {
    for (size_t i = 0; i < count; i++) {
        if (strcmp(word, words[i]) == 0) {
            return true;
        }
    }
    return false;
}
#define IS_ANY_OF(word, words) is_any_of(word, words, sizeof(words) / sizeof((words)[0]))

// `else`, `is` and `in` continue what stands before them.
static bool is_infix_word(const char *word) {
    static const char *const INFIX[] = {"else", "is", "in"};
    return IS_ANY_OF(word, INFIX);
}

// What makes a contextual keyword one.
enum Follower {
    NOT_CONTEXTUAL,
    NAME_FOLLOWS,
    VALUE_FOLLOWS,
    STRING_FOLLOWS,
};

static enum Follower follower_of(const char *word) {
    static const char *const BEFORE_NAMES[] = {
        "app",    "component", "computed",  "consume", "context", "draw",   "event", "exists",   "explore",
        "extern", "forall",    "gesture",   "go",      "intrinsic", "kernel", "layout", "mutating", "on",
        "platform", "private", "property", "provide",  "pure",    "render",  "service", "state", "static",  "template",
        "theme",  "type",      "use",
    };
    static const char *const BEFORE_VALUES[] = {"bind", "expect", "key", "raw", "watch", "when"};
    if (IS_ANY_OF(word, BEFORE_NAMES)) {
        return NAME_FOLLOWS;
    }
    if (IS_ANY_OF(word, BEFORE_VALUES)) {
        return VALUE_FOLLOWS;
    }
    return strcmp(word, "test") == 0 ? STRING_FOLLOWS : NOT_CONTEXTUAL;
}

// After a contextual keyword: whether something follows on the same line that makes it one. `state n`, `raw 4px`,
// `raw (a + b)` and `raw -1` have keywords; `state = 1`, `raw(a)`, `raw.a` and `raw - 1` have names.
static bool is_followed(TSLexer *lexer, enum Follower follower, bool is_expect) {
    bool spaced = false;
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t' || lexer->lookahead == '/') {
        spaced = true;
        if (lexer->lookahead == '/') {
            advance(lexer);
            if (lexer->lookahead != '*') {
                return false;
            }
            advance(lexer);
            skip_block_comment(lexer);
            continue;
        }
        advance(lexer);
    }
    int32_t c = lexer->lookahead;
    if (follower == STRING_FOLLOWS) {
        while (lexer->lookahead == '#') {
            advance(lexer);
        }
        return lexer->lookahead == '"';
    }
    if (is_name_start(c)) {
        char next[WORD_SIZE];
        read_word(lexer, next);
        static const char *const AFTER_NAMES[] = {"as", "case", "for"};
        if (is_infix_word(next) || IS_ANY_OF(next, AFTER_NAMES)) {
            return false;
        }
        // `case template if x > 0`, but `raw if small { 1px } else { 2px }`
        if (follower == NAME_FOLLOWS && strcmp(next, "if") == 0) {
            return false;
        }
        // `for x in state key x.id` and `watch state needs { net } { … }`, but `property key: string`
        bool is_needs = follower == NAME_FOLLOWS && strcmp(next, "needs") == 0;
        if (is_needs || strcmp(next, "key") == 0 || strcmp(next, "where") == 0) {
            while (lexer->lookahead == ' ') {
                advance(lexer);
            }
            return is_needs ? lexer->lookahead != '{' : !is_name_start(lexer->lookahead);
        }
        return true;
    }
    if (follower == NAME_FOLLOWS) {
        return false;
    }
    switch (c) {
        case '(':
            return spaced || is_expect;
        case '[':
            return spaced;
        case '"':
        case '\'':
        case '#':
            return true;
        case '.':
            advance(lexer);
            return spaced && lexer->lookahead != '.';
        case '-':
            advance(lexer);
            return spaced && !iswspace((wint_t)lexer->lookahead) && lexer->lookahead != '=' && lexer->lookahead != '>';
        case '!':
            advance(lexer);
            return lexer->lookahead != '=';
        default:
            return c >= '0' && c <= '9';
    }
}

// A contextual keyword that is a name here.
static bool scan_word_name(TSLexer *lexer) {
    int32_t c = lexer->lookahead;
    if (c < 'a' || c > 'w') {
        return false;
    }
    char word[WORD_SIZE];
    read_word(lexer, word);
    enum Follower follower = follower_of(word);
    if (follower == NOT_CONTEXTUAL) {
        return false;
    }
    lexer->mark_end(lexer);
    lexer->result_symbol = WORD_NAME;
    return !is_followed(lexer, follower, word[0] == 'e');
}

// After `.` and `func` every word on the same line is a name: `key.is(.enter)`.
static bool scan_member_name(TSLexer *lexer) {
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
        skip(lexer);
    }
    if (!is_name_start(lexer->lookahead) || iswupper((wint_t)lexer->lookahead)) {
        return false;
    }
    while (is_name_part(lexer->lookahead)) {
        advance(lexer);
    }
    lexer->mark_end(lexer);
    lexer->result_symbol = MEMBER_NAME;
    return true;
}

// At the first token after a line break: whether it can only continue the statement above. `-` starts a new one, and so
// do `(` and `[`.
static bool at_continuation(TSLexer *lexer) {
    switch (lexer->lookahead) {
        case '.':
        case '?':
        case '/':
        case '*':
        case '%':
        case '<':
        case '>':
        case '^':
        case '&':
        case '|':
        case '+':
        case '=':
        case ',':
        case ':':
        case ';':
        case ')':
        case ']':
        case '{':
        case '}':
            return true;
        case '!':
            advance(lexer);
            return lexer->lookahead == '=';
        case '-':
            advance(lexer);
            return lexer->lookahead == '=' || lexer->lookahead == '>';
        case 'e':
        case 'i': {
            char word[WORD_SIZE];
            read_word(lexer, word);
            return is_infix_word(word);
        }
        default:
            return false;
    }
}

// Line breaks that end statements, strings in which nothing is special, and contextual keywords that are names.
static bool scan_words_and_breaks(TSLexer *lexer, bool break_valid, bool word_valid, const bool *valid_symbols) {
    bool found = false;
    lexer->mark_end(lexer);
    for (;;) {
        if (lexer->eof(lexer)) {
            return false;
        }
        int32_t c = lexer->lookahead;
        if (iswspace((wint_t)c)) {
            found |= is_break(c);
            skip(lexer);
            continue;
        }
        if (c != '/' || !found || !break_valid) {
            break;
        }
        // The next statement comes after the comments. A comment on the line that may end here is a token of its own.
        advance(lexer);
        if (lexer->lookahead == '/') {
            while (!lexer->eof(lexer) && !is_break(lexer->lookahead)) {
                advance(lexer);
            }
        } else if (lexer->lookahead == '*') {
            advance(lexer);
            skip_block_comment(lexer);
        } else {
            return false;
        }
    }
    if (found && break_valid) {
        // Empty, before the white space.
        lexer->result_symbol = LINE_BREAK;
        return !at_continuation(lexer);
    }
    if (lexer->lookahead == '#') {
        enum Raw raw = skip_raw_string(lexer, 0);
        lexer->mark_end(lexer);
        lexer->result_symbol = raw == RAW_OVER_LINES ? RAW_MULTILINE_STRING : RAW_STRING;
        return raw != NOT_RAW && valid_symbols[lexer->result_symbol];
    }
    return word_valid && scan_word_name(lexer);
}

void *tree_sitter_mosaic_external_scanner_create(void) { return NULL; }

void tree_sitter_mosaic_external_scanner_destroy(void *payload) { (void)payload; }

unsigned tree_sitter_mosaic_external_scanner_serialize(void *payload, char *buffer) {
    (void)payload;
    (void)buffer;
    return 0;
}

void tree_sitter_mosaic_external_scanner_deserialize(void *payload, const char *buffer, unsigned length) {
    (void)payload;
    (void)buffer;
    (void)length;
}

bool tree_sitter_mosaic_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols) {
    (void)payload;
    // After a syntax error every token is allowed. Only line breaks and names are of use then.
    if (!valid_symbols[RECOVERING]) {
        if (valid_symbols[STRING_TEXT]) {
            return scan_string_text(lexer, false);
        }
        if (valid_symbols[MULTILINE_STRING_TEXT]) {
            return scan_string_text(lexer, true);
        }
        if (valid_symbols[DOC_TEXT]) {
            return scan_doc_text(lexer);
        }
        if (valid_symbols[BLOCK_COMMENT_REST]) {
            skip_block_comment(lexer);
            lexer->mark_end(lexer);
            lexer->result_symbol = BLOCK_COMMENT_REST;
            return true;
        }
        if (valid_symbols[TYPE_ARGUMENTS_OPEN] && lexer->lookahead == '<') {
            return scan_type_arguments_open(lexer);
        }
        if (valid_symbols[MEMBER_NAME]) {
            return scan_member_name(lexer);
        }
    }
    return scan_words_and_breaks(lexer, valid_symbols[LINE_BREAK], valid_symbols[WORD_NAME], valid_symbols);
}
