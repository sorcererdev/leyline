from ..base import alpha
from .. import base
from . import base as sib


def t():
    alpha()
    base.beta()
    return sib.beta()
