"""AI Memory Harness: shared local memory for every AI tool."""
from .harness import AIHarness, CommandLineToolAdapter, Plugin, ToolAdapter

__version__ = "0.1.0"
__all__ = ["AIHarness", "CommandLineToolAdapter", "Plugin", "ToolAdapter"]
