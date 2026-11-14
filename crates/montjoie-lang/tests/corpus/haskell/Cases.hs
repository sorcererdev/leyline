module Cases where

data Shape = Circle Double | Rect Double Double | Tri Double Double Double

size :: Shape -> Double
size s = case s of
    Circle r -> pi * r * r
    Rect w h -> w * h
    Tri a b c -> let p = (a + b + c) / 2 in sqrt (p * (p-a) * (p-b) * (p-c))

name :: Shape -> String
name s = case s of { Circle _ -> "circle" ; Rect _ _ -> "rect" ; Tri {} -> "tri" }

lookupAll :: Eq k => [k] -> [(k, v)] -> [Maybe v]
lookupAll ks kvs = [ case lookup k kvs of
                       Nothing -> Nothing
                       Just v  -> Just v
                   | k <- ks ]

firstChar :: String -> Char
firstChar str = case str of
  [] -> '?'
  (c:_) -> c
