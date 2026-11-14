import functools
from dataclasses import dataclass, field


class Plain():
    pass

class Base(object):
    x: int = 0
    names: list[str] = []

    def __init__(self, x): self.x = x

    @property
    def doubled(self): return self.x * 2

    @staticmethod
    @functools.cache
    def compute(value, *, scale = 1.0): return value * scale

    class Inner():
        LIMIT = 10
        def method(self): return self.LIMIT


@dataclass(frozen = True, slots = True)
class Point:
    x: float
    y: float = 0.0
    tags: tuple[str, ...] = field(default_factory = tuple)

    def distance(self, other: 'Point') -> float:
        return ((self.x - other.x) ** 2 + (self.y - other.y) ** 2) ** 0.5


@functools.lru_cache(maxsize = None)
def cached(n): return n if n < 2 else cached(n - 1) + cached(n - 2)
