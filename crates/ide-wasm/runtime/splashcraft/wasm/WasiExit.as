package splashcraft.wasm
{
	/** Thrown to end a program that calls exit(); Wasi.run catches it. */
	public class WasiExit extends Error
	{
		public var code:int;

		public function WasiExit(code:int)
		{
			super("The program ended with exit code " + code);
			this.code = code;
		}
	}
}
