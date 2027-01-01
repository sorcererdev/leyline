; The name a call calls, captured as `callee`: the function itself when it is a name,
; the last name of a dotted path (`g` in `mod.g()`).
(call function: (identifier) @callee)
(call function: (attribute attribute: (identifier) @callee))
