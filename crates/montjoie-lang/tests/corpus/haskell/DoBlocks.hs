module DoBlocks (main, greet, loop) where

import Control.Monad (forM_, when, unless)
import qualified Data.Map as Map
import System.IO

main :: IO ()
main = do
  hSetBuffering stdout NoBuffering
  name <- getLine
  let greeting = "Hello, " ++ name
  putStrLn greeting
  forM_ [1 .. 3 :: Int] $ \i -> do
    when (i > 1) $ print i
    unless (i > 2) (putStrLn "small")

greet :: String -> IO ()
greet n = do { putStr "Hi "; putStrLn n }

loop :: Int -> IO Int
loop n = do
    if n <= 0
      then return 0
      else do r <- loop (n - 1)
              return (r + n)

counts :: [String] -> Map.Map String Int
counts ws = Map.fromListWith (+) [ (w, 1) | w <- ws ]
