"""Recall: one shared, local, low-token memory for every AI tool."""
from .store import Store
from .context import build as build_context

__version__ = "0.4.0"
__all__ = ["Store", "build_context", "__version__"]
