__all__ = ["Base", "Child"]


class Base:
    def run(self):
        return 1

    @property
    def size(self):
        return 1

    @size.setter
    def size(self, value):
        pass


class Child(Base):
    def run(self):
        return 2


class Other(Base):
    def run(self):
        return 3


class Err(Exception):
    def with_traceback(self, tb):
        return self

    def mine(self):
        return 0
