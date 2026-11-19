module NamesA where

total :: [Int] -> Int -> Int
total prices tax =
  let base = foldr (+) 0 prices
      extra = base * tax `div` 100
   in if base > 1000 then base + extra else base
