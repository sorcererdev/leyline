import pkg

try:
    from pkg._c import explicit
except ImportError:
    def explicit():
        return 0


def t():
    explicit()
    pkg.sub.eta()
    pkg.sub.deep.eta()
