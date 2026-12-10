module Imports where

import System.IO (hPutStrLn, stderr)
import Data.List (sortBy, nub, foldl')
import qualified Data.Set as Set
import Data.Char (toUpper, isDigit)
import Control.Monad
import Data.Ord ( comparing )

shout :: String -> String
shout = map toUpper

digits :: String -> String
digits = filter isDigit

uniqueSorted :: Ord a => [a] -> [a]
uniqueSorted = Set.toList . Set.fromList

byLength :: [String] -> [String]
byLength = sortBy (comparing length) . nub

warn :: String -> IO ()
warn = hPutStrLn stderr

sumAll :: [Int] -> Int
sumAll = foldl' (+) 0

twice :: Monad m => m a -> m ()
twice act = replicateM_ 2 act
