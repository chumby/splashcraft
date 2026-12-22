// flash.errors.as — error classes of the SWF Player API.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.errors {
// An input or output error, such as a failed socket operation.
class IOError extends Error {
	function IOError(message:String = "");
}
// Raised when reading past the end of the available data.
class EOFError extends IOError {
	function EOFError(message:String = "");
}
// Raised when a method is called in a state that does not allow it.
class IllegalOperationError extends Error {
	function IllegalOperationError(message:String = "", id:int = 0);
}
// Raised when a loaded SWF file is corrupt.
class InvalidSWFError extends Error {
	function InvalidSWFError(message:String = "", id:int = 0);
}
// Raised when a memory allocation fails.
class MemoryError extends Error {
	function MemoryError(message:String = "");
}
// Raised when a script runs longer than the script time limit.
class ScriptTimeoutError extends Error {
	function ScriptTimeoutError(message:String = "");
}
// Raised when the call stack runs out of space, usually from unbounded recursion.
class StackOverflowError extends Error {
	function StackOverflowError(message:String = "");
}
}
