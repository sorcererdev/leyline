import pkg
from pkg import Child, aided


def test_it(thing):
    pkg.helper()
    aided()
    pkg.Base().run()
    Child().run()
    thing.run()
    pkg.Base().size = 2
