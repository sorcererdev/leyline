'''Strings in every style the formatter might rewrite.'''
import re

GREETING = 'hello'
SHOUT = "HELLO"
PATTERN = R'\d+\s*'
RAW_BYTES = Rb'\x00'
DATA = B'abc'
BLOCK = '''one
two'''
QUOTED = 'say "hi"'
APOSTROPHE = "it's"

def describe(name, count):
    '''Describe a thing.

    More words.
    '''
    label = F'{name!r:>10}: {count:,d}'
    nested = f'{SHOUT.lower()} and {GREETING["x"] if False else name}'
    debug = f'{ count = } {name=!s}'
    spec = f"{count:{width}.{precision}f}" if (width := 8) and (precision := 2) else ''
    return label + nested + debug + spec

class Message:
    'A message.'
    kind = 'text'

    def render(self, parts):
        "Join the parts."
        return ', '.join(f'<{p}>' for p in parts if re.match(PATTERN, p))

def escapes():
    return ['\n', '\t', "\\", "'", b'\xff', r'\n']
