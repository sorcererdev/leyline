{-# LANGUAGE ScopedTypeVariables #-}
module Classes where

class Container f where
  empty :: f a
  insert :: a -> f a -> f a
  toL :: f a -> [a]
  toL _ = []

newtype Box a = Box [a]

instance Container Box where
  empty = Box []
  insert x (Box xs) = Box (x:xs)
  toL (Box xs) = xs

class (Eq a) => Named a where
  nameOf :: a -> String

instance Named Bool where
  nameOf True = "yes"
  nameOf False = "no"

instance Show a => Show (Box a) where
  show (Box xs) = "Box " ++ show xs

size :: forall f a. Container f => f a -> Int
size = length . toL

class Marker a where

instance Marker Bool where

data Void' where

class Pretty a where { pretty :: a -> String ; pretty _ = "" }
