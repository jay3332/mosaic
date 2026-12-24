; Documentation is Markdown. The lines of one comment are read together.
((doc_comment
  (doc_content) @injection.content)
  (#set! injection.language "markdown")
  (#set! injection.combined))

((module_doc_comment
  (doc_content) @injection.content)
  (#set! injection.language "markdown")
  (#set! injection.combined))
