module Operators ((<+>), (|>), apply, compose, sections) where

infixl 6 <+>
infixl 1 |>

(<+>) :: Int -> Int -> Int
a <+> b = a + b

(|>) :: a -> (a -> b) -> b
x |> f = f x

apply :: (a -> b) -> a -> b
apply f x = f $ x

compose :: (b -> c) -> (a -> b) -> a -> c
compose f g = f . g

sections :: [Int] -> [Int]
sections = map (subtract 1) . map (+ 1) . map (2 *) . filter (/= 0)

negatives :: [Int]
negatives = [ -1, (- 2), negate 3, 4 - 5 ]

{-# INLINE divides #-}
divides :: Int -> Int -> Bool
divides d n = n `mod` d == 0

pipeline :: [Int] -> Int
pipeline xs = xs |> filter even |> map (* 3) |> sum
