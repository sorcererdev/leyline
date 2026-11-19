class Ledger:
    def __init__(self, owner):
        self.owner = owner
        self.entries = []
        self.closed = False

    def post(self, amount, memo):
        if self.closed:
            raise ValueError(memo)
        self.entries.append((amount, memo))
        return len(self.entries)

    def balance(self):
        total = 0
        for amount, memo in self.entries:
            total += amount
        return total
