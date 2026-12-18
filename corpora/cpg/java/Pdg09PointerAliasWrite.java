// @contract PDG-09_POINTER_ALIAS_WRITE
// @min_lang_version 8
// @constructs object_alias_field_write, array_alias_write, assignment_expression
// @assert DATA_DEP(obj_alias_write, read_obj, orig)
// @assert DATA_DEP(arr_alias_write, read_arr, arr)
// @assert NO_DATA_DEP(unrelated_write, read_obj, other)
package cpgspec;

public class Pdg09PointerAliasWrite {
    private static final class Box {
        int val;
        Box(int val) {
            this.val = val;
        }
    }

    public static int run() {
        Box orig = new Box(1);
        Box alias = orig;
        int[] arr = new int[] { 2 };
        int[] arrAlias = arr;
        int other = 3;
        alias.val = 99; // @site obj_alias_write
        arrAlias[0] = 88; // @site arr_alias_write
        other = 100; // @site unrelated_write
        int a = orig.val; // @site read_obj
        int b = arr[0]; // @site read_arr
        return a + b + other - other;
    }
}
