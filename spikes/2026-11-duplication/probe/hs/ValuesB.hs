module ValuesB where

greeting :: String -> Int -> String
greeting name visits =
  if visits > 10
    then "Good to see you, " ++ name ++ "?"
    else "Hi, " ++ name ++ ";"
