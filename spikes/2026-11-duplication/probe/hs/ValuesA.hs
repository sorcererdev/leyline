module ValuesA where

greeting :: String -> Int -> String
greeting name visits =
  if visits > 3
    then "Welcome back, " ++ name ++ "!"
    else "Hello, " ++ name ++ "."
