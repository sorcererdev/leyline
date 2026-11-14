module Records (Item(..),
  Order (..), total,
  rename) where

import Data.Maybe (fromMaybe,
  maybe)

-- | An item on a shelf.
data Item = Item { itemName :: String
                 , itemPrice :: Int
                 , itemTags :: [String] }
  deriving (Show, Eq)

data Order = Order
  { orderItems :: [Item], orderNote :: Maybe String }
  deriving Show

newtype Sku = Sku { unSku :: Int } deriving (Eq,Ord)

total :: Order -> Int
total Order{orderItems = is} = sum (map itemPrice is)

rename :: String -> Item -> Item
rename n i = i { itemName = n, itemTags = "renamed" : itemTags i }

note :: Order -> String
note o = fromMaybe "" (orderNote o)

emptyOrder :: Order
emptyOrder = Order { orderItems = [], orderNote = Nothing }
