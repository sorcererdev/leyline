from os import (path, sep,)
from typing import (Any,
    Optional)
import sys; import os

counter = 0

def side_effects(items: list[Any], flag: Optional[bool] = None) -> None:
    global counter
    counter += 1; counter -= 0
    assert items, 'items must not be empty and this message is long enough to wrap the line'
    del items[0], items[-1]
    if flag: print(path.join(sep, 'tmp'), file = sys.stderr)
    else: print(os.getcwd())

def generator(limit):
    total = yield
    while total < limit:
        total += (yield total)
    yield from range(limit)

def nested_definitions():
    def helper(x):
        return x * 2
    class Local: value = helper(2)
    return Local

def annotations(x: 'int', *args: int, **kwargs: str) -> dict[str, list[int]]:
    result: dict[str, list[int]] = {}
    return result
