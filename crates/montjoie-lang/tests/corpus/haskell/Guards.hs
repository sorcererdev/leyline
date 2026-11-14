module Guards where

classify :: Int -> String
classify n | n < 0 = "negative"
           | n == 0    = "zero"
           | n < 10, even n = "small even"
           | otherwise = "large"

describe :: Maybe Int -> String
describe m
  | Just x <- m, x > 100 = "big"
  | Just _ <- m = "some"
  | otherwise = "none"

clamp :: Int -> Int -> Int -> Int
clamp lo hi x
    | x < lo = lo
    | x > hi = hi
    | True   = x

sign :: Int -> Int
sign x = if x > 0 then 1 else if x < 0 then -1 else 0
