module Strings (greeting, quote, tab, chars, Escapes (..)) where

greeting :: String
greeting = "Hello, \"world\"\n"

quote :: Char
quote = '\''

tab :: String
tab = "a\tb\\c"

chars :: [Char]
chars = ['a', '\n', '\x41', '\65']

data Escapes = Escapes { esc :: String } deriving Show

unicode :: String
unicode = "caf\233 \x2603"

raw :: Int
raw = 0xFF + 0o17 + 1_000
