class Journal:
    def __init__(self, author):
        self.author = author
        self.notes = []
        self.sealed = False

    def record(self, weight, title):
        if self.sealed:
            raise ValueError(title)
        self.notes.append((weight, title))
        return len(self.notes)

    def weight(self):
        heavy = 0
        for weight, title in self.notes:
            heavy += weight
        return heavy
