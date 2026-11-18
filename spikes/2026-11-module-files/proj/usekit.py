from .kit import tool, LIMIT
from .kit.tool import run
import proj.kit.tool
import logging
from . import logging as mylog


def t():
    logging.info("x")
    mylog.setup()
    return tool.run() + LIMIT + run() + proj.kit.tool.run()
