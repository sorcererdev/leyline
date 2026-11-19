module NamesB where

summed :: [Int] -> Int -> Int
summed weights margin =
  let whole = foldr (+) 0 weights
      spare = whole * margin `div` 100
   in if whole > 1000 then whole + spare else whole
