module WhereLet where

area :: Double -> Double -> Double
area w h = base * height
  where base = w
        height = h

perimeter :: Double -> Double -> Double
perimeter w h =
  let twice x = 2 * x
      sides = w + h
  in twice sides

hypot :: Double -> Double -> Double
hypot a b = sqrt (sq a + sq b) where
  sq :: Double -> Double
  sq x = x * x

nested :: Int -> Int
nested n = let a = n + 1 in let b = a * 2 in b - 1

shadow :: Int -> Int
shadow x = go x
  where
    go 0 = 0
    go k = k + go (k - 1)
