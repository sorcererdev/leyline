SINGLE = (1,)
EMPTY = ()
PAIR = 1, 2
MATRIX = [[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12], [13, 14, 15]]
CONFIG = {'name': 'montjoie', 'version': (1, 2, 3), 'features': {'hash': True, 'rules': [1, 2]}, 'tags': {'a', 'b'}}

def index(table, row, column):
    cell = table[row, column]
    sliced = table[row:column, ::2]
    single = table[row,]
    return cell, sliced, single

def comprehensions(items):
    squares = [x ** 2 for x in items if x % 2 == 0 and x > 10 and x < 1000 and x not in (13, 17)]
    lookup = {key: value for key, value in zip(items, range(len(items))) if key is not None}
    unique = {item for item in items}
    total = sum(x for x in items)
    return squares, lookup, unique, total

def unpack(pairs):
    for (left, right) in pairs:
        yield left
    for left, in pairs:
        yield left
    first, *rest = pairs
    (a, b), c = rest[0], rest[1]
    return first

def returns_tuple(alpha_value, beta_value, gamma_value, delta_value, epsilon_value):
    return alpha_value, beta_value, gamma_value, delta_value, epsilon_value

def returns_one(x):
    return x,
