// @contract PDG-10_PATTERN_MATCH_BINDING
// @min_lang_version 25
// @constructs pattern_matching_instanceof, pattern_matching_switch, record_deconstruction_pattern, switch_when_guard, unnamed_pattern_variable
// @assert DATA_DEP(bind_pair, use_pair, head)
// @assert DATA_DEP(bind_str, use_str, s)
// @assert NO_DATA_DEP(bind_pair, use_str, head)
// @assert NO_DATA_DEP(bind_str, use_pair, s)
package cpgspec;

public class Pdg10PatternMatchBinding {
    public record Pair(String head, int tail) {}

    public static int run(Object obj) {
        if (obj instanceof String s && s.length() > 1) { // @site bind_str
            return s.length(); // @site use_str
        }
        return switch (obj) {
            case Pair(String head, _) when !head.isEmpty() -> // @site bind_pair
                head.length(); // @site use_pair
            default -> 0;
        };
    }
}
