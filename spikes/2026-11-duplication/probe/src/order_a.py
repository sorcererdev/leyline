class Queue:
    def __init__(self, name):
        self.name = name
        self.items = []
        self.pushed = 0
        self.popped = 0

    def push(self, item, urgent):
        if urgent:
            self.items.insert(0, item)
        else:
            self.items.append(item)
        self.pushed += 1
        return len(self.items)

    def pop(self, default):
        if not self.items:
            return default
        self.popped += 1
        head = self.items[0]
        del self.items[0]
        return head

    def drain(self, limit):
        taken = []
        while self.items and len(taken) < limit:
            taken.append(self.pop(None))
        return taken
